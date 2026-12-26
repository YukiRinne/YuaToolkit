use super::model::MetadataCandidate;
use reqwest::{blocking::Client, redirect::Policy};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};
use unicode_normalization::UnicodeNormalization;

const TRANSLATION_URL: &str = "https://api.mymemory.translated.net/get";
const MAX_SEGMENT_BYTES: usize = 480;
const MAX_RESPONSE_BYTES: usize = 512 * 1024;
const CACHE_KEY_VERSION: &str = "v2";
static CACHE_LOCK: Mutex<()> = Mutex::new(());
static GLOSSARY: OnceLock<HashMap<String, String>> = OnceLock::new();

pub(crate) struct LocalizedMetadata {
    pub(crate) candidate: MetadataCandidate,
    pub(crate) description_original: String,
    pub(crate) description_incomplete: bool,
    pub(crate) translation_source: String,
    pub(crate) warnings: Vec<String>,
}

pub(crate) struct LocalizationClient {
    client: Client,
    endpoint: String,
    cache_path: PathBuf,
    cache: HashMap<String, String>,
    pending_cache: HashMap<String, String>,
    deadline: Instant,
    service_error: Option<String>,
}

impl LocalizationClient {
    pub(crate) fn new(data_dir: &Path) -> Result<Self, String> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(4))
            .timeout(Duration::from_secs(8))
            .redirect(Policy::none())
            .user_agent(concat!("YuaToolkit/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|error| format!("创建中文翻译客户端失败: {error}"))?;
        let cache_path = data_dir.join("translation-cache.zh-CN.json");
        let cache = read_cache(&cache_path);
        Ok(Self {
            client,
            endpoint: TRANSLATION_URL.into(),
            cache_path,
            cache,
            pending_cache: HashMap::new(),
            deadline: Instant::now() + Duration::from_secs(45),
            service_error: None,
        })
    }

    pub(crate) fn localize(&mut self, candidate: MetadataCandidate) -> LocalizedMetadata {
        let localized = LocalizedMetadata::with_translator(candidate, |text, language| {
            self.translate(text, language)
        });
        self.persist_cache();
        localized
    }
}

impl LocalizedMetadata {
    pub(crate) fn offline(candidate: MetadataCandidate, error: String) -> Self {
        // The bundled glossary and already-Chinese paragraphs work without HTTP.
        Self::with_translator(candidate, |_, _| Err(error.clone()))
    }

    fn with_translator(
        mut candidate: MetadataCandidate,
        translate: impl FnMut(&str, &str) -> Result<String, String>,
    ) -> Self {
        let mut warnings = Vec::new();
        let mut tags_translated = false;
        let original = plain_text(&candidate.description);
        let description = Self::localize_description(&original, translate);
        candidate.description = description.text;
        if description.failed > 0 {
            let detail = description
                .first_error
                .unwrap_or_else(|| "翻译服务暂不可用".into());
            warnings.push(format!(
                "介绍部分未完成汉化，{} 个原始段落翻译失败：{}",
                description.failed, detail
            ));
        }

        let glossary = glossary();
        for tag in &mut candidate.tags {
            let original = tag
                .original
                .as_deref()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or(&tag.name)
                .to_string();
            if let Some(translated) = glossary.get(&normalize_tag(&original)) {
                let translated = translated.trim();
                if !translated.is_empty() {
                    tag.original = Some(original);
                    tag.name = translated.to_string();
                    tags_translated = true;
                }
            } else if tag.name.trim().is_empty() {
                tag.name = original;
            }
        }
        let mut originals = HashSet::new();
        candidate.tags.retain(|tag| {
            let canonical = tag
                .original
                .as_deref()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or(&tag.name);
            originals.insert(normalize_tag(canonical))
        });
        Self {
            candidate,
            description_original: if description.attempted {
                original
            } else {
                String::new()
            },
            description_incomplete: description.failed > 0,
            translation_source: translation_source_label(
                description.translated > 0,
                tags_translated,
            ),
            warnings,
        }
    }

    fn localize_description(
        text: &str,
        mut translate: impl FnMut(&str, &str) -> Result<String, String>,
    ) -> DescriptionLocalization {
        let mut localized = DescriptionLocalization::default();
        for line in text.split_inclusive('\n') {
            let (prefix, paragraph, suffix) = split_layout(line);
            let language = source_language(paragraph);
            if !language.is_some_and(|language| should_translate_paragraph(paragraph, language)) {
                localized.text.push_str(line);
                continue;
            }
            localized.attempted = true;
            match translate(paragraph, language.expect("checked language")) {
                Ok(translated) => {
                    localized.text.push_str(prefix);
                    localized.text.push_str(&translated);
                    localized.text.push_str(suffix);
                    localized.translated += 1;
                }
                Err(error) => {
                    localized.text.push_str(line);
                    localized.failed += 1;
                    if localized.first_error.is_none() {
                        localized.first_error = Some(error);
                    }
                }
            }
        }
        localized
    }
}

impl LocalizationClient {
    fn translate(&mut self, text: &str, language: &str) -> Result<String, String> {
        let mut translated = String::new();
        for chunk in translation_chunks(text) {
            let value = if !has_translatable_content(&chunk.text) {
                chunk.text
            } else {
                let segment_key = cache_key(language, &chunk.text);
                match self.cache.get(&segment_key).cloned() {
                    Some(value)
                        if is_valid_translation(&value)
                            && value.trim() != decode_entities(chunk.text.trim()) =>
                    {
                        value
                    }
                    _ => {
                        if let Some(error) = &self.service_error {
                            return Err(error.clone());
                        }
                        match self.translate_segment(&chunk.text, language) {
                            Ok(value) => {
                                self.cache.insert(segment_key.clone(), value.clone());
                                self.pending_cache.insert(segment_key, value.clone());
                                value
                            }
                            Err(error) => {
                                self.service_error = Some(error.clone());
                                return Err(error);
                            }
                        }
                    }
                }
            };
            translated.push_str(&value);
            translated.push_str(&chunk.trailing);
        }
        if text.trim().is_empty() {
            return Ok(text.to_string());
        }
        if !is_valid_translation(&translated) {
            return Err("翻译服务未返回有效中文译文".into());
        }
        Ok(translated)
    }

    fn translate_segment(&self, text: &str, language: &str) -> Result<String, String> {
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err("翻译等待超时，可稍后重新匹配资料".into());
        }
        let response = self
            .client
            .get(&self.endpoint)
            .timeout(remaining.min(Duration::from_secs(8)))
            .query(&[
                ("q", text),
                ("langpair", &format!("{language}|zh-CN")),
                ("mt", "1"),
            ])
            .send()
            // The URL contains the source paragraph and warnings are persisted.
            .map_err(|error| format!("中文翻译请求失败: {}", error.without_url()))?;
        let status = response.status();
        let mut bytes = Vec::new();
        response
            .take((MAX_RESPONSE_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|error| format!("读取中文翻译响应失败: {error}"))?;
        if bytes.len() > MAX_RESPONSE_BYTES {
            return Err("翻译响应超过大小上限".into());
        }
        let parsed = serde_json::from_slice::<TranslationResponse>(&bytes).ok();
        if parsed
            .as_ref()
            .is_some_and(|response| response.quota_finished)
        {
            return Err("翻译服务当日额度已用完".into());
        }
        if !status.is_success() {
            return Err(format!("翻译服务返回 HTTP {}", status.as_u16()));
        }
        let response = parsed.ok_or_else(|| "翻译响应无效".to_string())?;
        if response.response_status != 200 {
            return Err(format!("翻译服务暂不可用：{}", response.response_details));
        }
        if looks_like_service_error(&response.response_details) {
            return Err("翻译服务暂不可用".into());
        }
        let translated = decode_entities(response.response_data.translated_text.trim());
        if !is_valid_translation(&translated) || translated.trim() == decode_entities(text.trim()) {
            return Err("翻译服务未返回有效中文译文".into());
        }
        Ok(translated)
    }

    fn persist_cache(&mut self) {
        if self.pending_cache.is_empty() {
            return;
        }
        let _guard = CACHE_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut cache = read_cache(&self.cache_path);
        // Merge only new translations; a stale client must not overwrite newer disk entries.
        cache.extend(self.pending_cache.clone());
        if cache.len() > 10_000 {
            return;
        }
        let Ok(bytes) = serde_json::to_vec(&cache) else {
            return;
        };
        if super::store::atomic_write(&self.cache_path, |file| {
            std::io::Write::write_all(file, &bytes).map_err(|error| error.to_string())
        })
        .is_ok()
        {
            self.pending_cache.clear();
        }
    }
}

#[derive(Default)]
struct DescriptionLocalization {
    text: String,
    attempted: bool,
    translated: usize,
    failed: usize,
    first_error: Option<String>,
}

struct TranslationChunk {
    text: String,
    trailing: String,
}

fn split_layout(text: &str) -> (&str, &str, &str) {
    let Some(start) = text.find(|character: char| !character.is_whitespace()) else {
        return ("", "", text);
    };
    let end = text
        .rfind(|character: char| !character.is_whitespace())
        .map(|index| index + text[index..].chars().next().map_or(0, char::len_utf8))
        .unwrap_or(start);
    (&text[..start], &text[start..end], &text[end..])
}

fn translation_chunks(text: &str) -> Vec<TranslationChunk> {
    let mut chunks: Vec<TranslationChunk> = Vec::new();
    let mut offset = 0;
    while offset < text.len() {
        let mut end = (offset + MAX_SEGMENT_BYTES).min(text.len());
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        if end < text.len() {
            if let Some((index, character)) = text[offset..end]
                .char_indices()
                .rev()
                .find(|(_, character)| character.is_whitespace())
            {
                end = offset + index + character.len_utf8();
                while end < text.len() {
                    let character = text[end..].chars().next().unwrap();
                    if !character.is_whitespace() {
                        break;
                    }
                    end += character.len_utf8();
                }
            }
        }
        let raw = &text[offset..end];
        let content_end = raw.trim_end_matches(char::is_whitespace).len();
        if content_end == 0 {
            if let Some(previous) = chunks.last_mut() {
                previous.trailing.push_str(raw);
            }
        } else {
            chunks.push(TranslationChunk {
                text: raw[..content_end].to_string(),
                trailing: raw[content_end..].to_string(),
            });
        }
        offset = end;
    }
    chunks
}

fn cache_key(language: &str, text: &str) -> String {
    format!(
        "{CACHE_KEY_VERSION}:{language}:{:x}",
        Sha256::digest(text.as_bytes())
    )
}

fn translation_source_label(description: bool, tags: bool) -> String {
    match (description, tags) {
        (true, true) => "MyMemory；内置标签词库".into(),
        (true, false) => "MyMemory".into(),
        (false, true) => "内置标签词库".into(),
        (false, false) => String::new(),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TranslationResponse {
    #[serde(default)]
    response_data: TranslationData,
    response_status: u16,
    #[serde(default)]
    quota_finished: bool,
    #[serde(default)]
    response_details: String,
}
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TranslationData {
    #[serde(default)]
    translated_text: String,
}

fn read_cache(path: &Path) -> HashMap<String, String> {
    if fs::metadata(path).map_or(true, |metadata| metadata.len() > 16 * 1024 * 1024) {
        return HashMap::new();
    }
    fs::read(path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}
fn glossary() -> &'static HashMap<String, String> {
    GLOSSARY.get_or_init(|| {
        #[derive(Deserialize)]
        struct Glossary {
            tags: BTreeMap<String, serde_json::Value>,
        }

        let curated = serde_json::from_str::<Glossary>(include_str!(
            "../../../src/data/game-tags.zh-CN.json"
        ))
        .expect("bundled tag glossary")
        .tags;
        let vndb = serde_json::from_str::<BTreeMap<String, serde_json::Value>>(include_str!(
            "../../../src/data/vndb-tags.zh-CN.json"
        ))
        .expect("bundled VNDB tag glossary");
        let mut merged = HashMap::new();
        add_glossary(&mut merged, vndb);
        add_glossary(&mut merged, curated);
        merged
    })
}
fn add_glossary(
    merged: &mut HashMap<String, String>,
    entries: BTreeMap<String, serde_json::Value>,
) {
    // Sorted raw keys resolve aliases; curated entries are applied last.
    for (source, value) in entries {
        if source.starts_with('_') {
            continue;
        }
        let Some(translated) = value
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty())
        else {
            continue;
        };
        let canonical = normalize_tag(&source);
        if !canonical.is_empty() {
            merged.insert(canonical, translated.to_string());
        }
    }
}
fn normalize_tag(text: &str) -> String {
    let normalized: String = text.nfkc().collect();
    normalized
        .trim()
        .to_lowercase()
        .replace(['_', '-'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
fn contains_han(text: &str) -> bool {
    text.chars()
        .any(|c| matches!(c, '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}'))
}
fn is_valid_translation(text: &str) -> bool {
    !text.trim().is_empty() && contains_han(text) && !looks_like_service_error(text)
}
fn looks_like_service_error(text: &str) -> bool {
    let lower = text.to_lowercase();
    [
        "mymemory warning",
        "quota",
        "usage limit",
        "too many requests",
        "request limit",
        "invalid language",
        "invalid request",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}
fn source_language(text: &str) -> Option<&'static str> {
    let ascii_letters = text.chars().filter(|c| c.is_ascii_alphabetic()).count();
    let ascii_words = text
        .split(|character: char| !character.is_ascii_alphabetic())
        .filter(|word| word.len() >= 2)
        .count();
    let kana_letters = text
        .chars()
        .filter(|c| matches!(c, '\u{3040}'..='\u{30ff}' | '\u{31f0}'..='\u{31ff}'))
        .count();
    let han_letters = text
        .chars()
        .filter(|c| matches!(c, '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}'))
        .count();
    let cjk_letters = kana_letters + han_letters;
    if ascii_letters >= 8 && ascii_words >= 2 && ascii_letters > cjk_letters * 2 {
        return Some("en");
    }
    if ascii_letters >= 4
        && ascii_words >= 1
        && han_letters <= 2
        && kana_letters == 0
        && text.chars().any(char::is_whitespace)
    {
        return Some("en");
    }
    if kana_letters > 0 {
        Some("ja")
    } else if han_letters == 0 && ascii_letters >= 3 {
        Some("en")
    } else {
        None
    }
}
fn has_translatable_content(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() || is_standalone_url(trimmed) {
        return false;
    }
    trimmed.chars().any(char::is_alphabetic)
}
fn is_standalone_url(text: &str) -> bool {
    if text.chars().any(char::is_whitespace) {
        return false;
    }
    let lower = text.to_lowercase();
    lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("www.")
        || (lower.contains('.')
            && lower.split('.').all(|part| {
                !part.is_empty()
                    && part.chars().all(|character| {
                        character.is_ascii_alphanumeric() || "-_/?:#%&=+".contains(character)
                    })
            }))
}
fn should_translate_paragraph(text: &str, language: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() || is_standalone_url(trimmed) {
        return false;
    }
    let whitespace_words = trimmed.split_whitespace().count();
    let letters = trimmed
        .chars()
        .filter(|character| character.is_alphabetic())
        .count();
    match language {
        "en" => whitespace_words >= 2 && letters >= 3,
        "ja" => {
            let kana = trimmed
                .chars()
                .filter(|character| matches!(character, '\u{3040}'..='\u{30ff}'))
                .count();
            kana >= 2 && (whitespace_words >= 2 || letters >= 8)
        }
        _ => false,
    }
}
fn decode_entities(text: &str) -> String {
    text.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .replace("&nbsp;", " ")
}
fn plain_text(text: &str) -> String {
    let mut output = String::new();
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        if character != '[' && character != '<' {
            output.push(character);
            continue;
        }
        let close = if character == '[' { ']' } else { '>' };
        let mut markup = String::new();
        let mut closed = false;
        for character in characters.by_ref() {
            if character == close {
                closed = true;
                break;
            }
            markup.push(character);
        }
        let lower = markup.trim().to_ascii_lowercase();
        let name = lower
            .split(['=', ' '])
            .next()
            .unwrap_or_default()
            .trim_matches('/');
        if closed
            && matches!(
                name,
                "b" | "i"
                    | "u"
                    | "s"
                    | "url"
                    | "a"
                    | "quote"
                    | "spoiler"
                    | "code"
                    | "img"
                    | "size"
                    | "color"
                    | "center"
                    | "align"
                    | "list"
                    | "li"
                    | "p"
                    | "div"
                    | "span"
                    | "br"
                    | "strong"
                    | "em"
            )
        {
            if name == "br" || matches!(lower.as_str(), "/p" | "/div" | "/quote") {
                output.push('\n');
            }
        } else {
            output.push(character);
            output.push_str(&markup);
            if closed {
                output.push(close);
            }
        }
    }
    decode_entities(&output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::games::{apply_metadata_text, model::Game, store::GameStore, test_support::TestDir};
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };

    fn candidate(description: &str, tags: &[(&str, Option<&str>)]) -> MetadataCandidate {
        let tags = tags
            .iter()
            .map(|(name, original)| {
                serde_json::json!({
                    "name": name,
                    "original": original,
                    "source": "vndb"
                })
            })
            .collect::<Vec<_>>();
        serde_json::from_value(serde_json::json!({
            "source": "vndb", "sourceId": "v1", "title": "Source Title",
            "description": description,
            "developer": "Studio Brand",
            "tags": tags
        }))
        .unwrap()
    }

    fn translation_body(text: &str) -> serde_json::Value {
        serde_json::json!({
            "responseData": {"translatedText": text},
            "responseStatus": 200
        })
    }

    enum StubReply {
        Json(serde_json::Value),
        HttpError(u16),
    }

    fn translation_server(replies: Vec<StubReply>) -> (String, thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/get", listener.local_addr().unwrap());
        listener.set_nonblocking(true).unwrap();
        let expected = replies.len();
        let server = thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(5);
            let mut requests = Vec::new();
            for reply in replies {
                loop {
                    match listener.accept() {
                        Ok((mut socket, _)) => {
                            socket
                                .set_read_timeout(Some(Duration::from_secs(2)))
                                .unwrap();
                            let mut bytes = Vec::new();
                            loop {
                                let mut part = [0; 4096];
                                let length = socket.read(&mut part).unwrap();
                                if length == 0 {
                                    break;
                                }
                                bytes.extend_from_slice(&part[..length]);
                                if bytes.windows(4).any(|part| part == b"\r\n\r\n") {
                                    break;
                                }
                            }
                            requests.push(String::from_utf8(bytes).unwrap());
                            let (status, body) = match reply {
                                StubReply::Json(body) => (200, body.to_string().into_bytes()),
                                StubReply::HttpError(status) => (status, b"{}".to_vec()),
                            };
                            write!(
                                socket,
                                "HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                body.len()
                            )
                            .unwrap();
                            socket.write_all(&body).unwrap();
                            break;
                        }
                        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                            assert!(
                                Instant::now() < deadline,
                                "expected {expected} translation requests"
                            );
                            thread::sleep(Duration::from_millis(10));
                        }
                        Err(error) => panic!("{error}"),
                    }
                }
            }
            requests
        });
        (endpoint, server)
    }

    fn unused_endpoint() -> (String, TcpListener) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}/get", listener.local_addr().unwrap());
        listener.set_nonblocking(true).unwrap();
        (endpoint, listener)
    }

    fn assert_no_request(listener: &TcpListener) {
        thread::sleep(Duration::from_millis(20));
        let error = listener.accept().unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::WouldBlock);
    }

    fn test_client(path: &Path, endpoint: String) -> LocalizationClient {
        let mut client = LocalizationClient::new(path).unwrap();
        client.client = Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_secs(1))
            .timeout(Duration::from_secs(2))
            .redirect(Policy::none())
            .build()
            .unwrap();
        client.endpoint = endpoint;
        client
    }

    #[test]
    fn merged_glossary_is_offline_and_keeps_distinct_canonical_originals() {
        let temp = TestDir::new("translation-offline-tags");
        let (endpoint, listener) = unused_endpoint();
        let mut client = test_client(temp.path(), endpoint.clone());
        let localized = client.localize(candidate(
            "这是已经完成的中文介绍。",
            &[
                ("Male Protagonist", None),
                ("Protagonist", None),
                ("Yuri", None),
                ("Girls' Love", None),
                ("yuri", None),
                ("Underwater Archaeology", None),
            ],
        ));
        assert_eq!(localized.candidate.tags.len(), 5);
        assert_eq!(localized.candidate.tags[0].name, "男主角");
        assert_eq!(
            localized.candidate.tags[0].original.as_deref(),
            Some("Male Protagonist")
        );
        assert_eq!(localized.candidate.tags[1].name, "主人公");
        assert_eq!(localized.candidate.tags[2].name, "百合");
        assert_eq!(
            localized.candidate.tags[2].original.as_deref(),
            Some("Yuri")
        );
        assert_eq!(localized.candidate.tags[3].name, "百合");
        assert_eq!(
            localized.candidate.tags[3].original.as_deref(),
            Some("Girls' Love")
        );
        assert_eq!(localized.candidate.tags[4].name, "Underwater Archaeology");
        assert_eq!(localized.candidate.tags[4].original, None);
        assert_eq!(localized.translation_source, "内置标签词库");
        assert!(localized.description_original.is_empty());
        assert!(localized.warnings.is_empty());
        assert_eq!(glossary().get(&normalize_tag("Ｙｕｒｉ")).unwrap(), "百合");
        drop(client);
        assert_no_request(&listener);
    }

    #[test]
    fn chinese_description_and_unknown_tags_never_use_the_network() {
        let temp = TestDir::new("translation-chinese");
        let (endpoint, listener) = unused_endpoint();
        let description = "  第一段中文。\n\n第二段仍为中文。\n";
        let mut client = test_client(temp.path(), endpoint);
        let localized = client.localize(candidate(description, &[("Unknown Tag", None)]));
        assert_eq!(localized.candidate.description, description);
        assert!(localized.description_original.is_empty());
        assert_eq!(localized.candidate.tags[0].name, "Unknown Tag");
        assert_eq!(localized.translation_source, "");
        assert!(localized.warnings.is_empty());
        drop(client);
        assert_no_request(&listener);
    }

    #[test]
    fn frontend_and_backend_share_canonical_alias_regression_cases() {
        #[derive(Deserialize)]
        struct Case {
            input: String,
            expected: String,
        }
        let cases: Vec<Case> = serde_json::from_str(include_str!(
            "../../../tests/fixtures/game-tag-localization.json"
        ))
        .unwrap();
        let temp = TestDir::new("translation-aliases");
        let (endpoint, listener) = unused_endpoint();
        let mut client = test_client(temp.path(), endpoint);
        for case in cases {
            let result = client.localize(candidate("", &[(&case.input, None)]));
            assert_eq!(
                result.candidate.tags[0].name, case.expected,
                "{}",
                case.input
            );
            assert!(result.warnings.is_empty());
        }
        let mut merged = HashMap::new();
        add_glossary(
            &mut merged,
            serde_json::from_value(serde_json::json!({
                "_metadata_string": "ignored", "Blank Tag": "  ", "Numeric Tag": 42
            }))
            .unwrap(),
        );
        assert!(merged.is_empty());
        drop(client);
        assert_no_request(&listener);
    }

    #[test]
    fn partial_description_failure_keeps_layout_and_original_failed_paragraphs() {
        let temp = TestDir::new("translation-partial");
        let (endpoint, server) = translation_server(vec![
            StubReply::Json(translation_body("第一段。")),
            StubReply::HttpError(503),
        ]);
        let description = "  First English paragraph.\n\n这是中文段落。\n\nSecond English paragraph.\n\nThird English paragraph.";
        let mut client = test_client(temp.path(), endpoint);
        let localized = client.localize(candidate(description, &[]));
        let requests = server.join().unwrap();
        assert_eq!(requests.len(), 2);
        assert!(requests
            .iter()
            .all(|request| request.contains("langpair=en%7Czh-CN")));
        assert_eq!(
            localized.candidate.description,
            "  第一段。\n\n这是中文段落。\n\nSecond English paragraph.\n\nThird English paragraph."
        );
        assert_eq!(localized.description_original, description);
        assert!(localized.description_incomplete);
        assert_eq!(localized.translation_source, "MyMemory");
        assert_eq!(localized.warnings.len(), 1);
        assert!(localized.warnings[0].contains("部分未完成"));
        assert!(localized.warnings[0].contains("2 个原始段落"));
        assert_eq!(client.cache.len(), 1);
    }

    #[test]
    fn partial_translation_failure_and_retry_preserve_the_description_as_a_unit() {
        let temp = TestDir::new("translation-apply-retry");
        let mut store = GameStore::open(temp.path().clone()).unwrap();
        let mut game = Game::imported("Title".into(), String::new(), String::new());
        game.description = "已有的中文介绍。".into();
        game.description_original = "Previous description.".into();
        game.translation_source = "原译者".into();
        let original = "First English paragraph.\nSecond English paragraph.";
        let incoming = candidate(original, &[("Yuri", None)]);
        let (endpoint, server) = translation_server(vec![
            StubReply::Json(translation_body("第一段。")),
            StubReply::HttpError(503),
        ]);
        let localized = test_client(temp.path(), endpoint).localize(incoming.clone());
        assert_eq!(server.join().unwrap().len(), 2);
        game.metadata_warnings = apply_metadata_text(&mut game, localized);
        store.library.games.push(game);
        store.save().unwrap();
        drop(store);

        let mut store = GameStore::open(temp.path().clone()).unwrap();
        let game = &mut store.library.games[0];
        assert_eq!(game.description, "已有的中文介绍。");
        assert_eq!(game.description_original, "Previous description.");
        assert_eq!(game.translation_source, "原译者；内置标签词库");
        assert_eq!(game.tags[0].name, "百合");
        assert!(game
            .metadata_warnings
            .iter()
            .any(|warning| warning.contains("保留已有介绍")));

        // The successful paragraph is cached; only the second one needs a retry.
        let (endpoint, server) =
            translation_server(vec![StubReply::Json(translation_body("第二段。"))]);
        let localized = test_client(temp.path(), endpoint).localize(incoming);
        assert_eq!(server.join().unwrap().len(), 1);
        game.metadata_warnings = apply_metadata_text(game, localized);
        assert!(game.metadata_warnings.is_empty());
        assert_eq!(game.description, "第一段。\n第二段。");
        assert_eq!(game.description_original, original);
        assert_eq!(game.translation_source, "MyMemory；内置标签词库");
    }

    #[test]
    fn unavailable_translator_preserves_existing_text_and_keeps_source_for_first_import() {
        let mut game = Game::imported("Title".into(), String::new(), String::new());
        let english = "A story about friendship.";
        let offline = || LocalizedMetadata::offline(candidate(english, &[]), "offline".into());
        assert!(!apply_metadata_text(&mut game, offline()).is_empty());
        assert_eq!(game.description, english);
        assert_eq!(game.description_original, english);
        assert!(game.translation_source.is_empty());

        game.description = "之前的中文介绍。".into();
        game.description_original = "Earlier original.".into();
        game.translation_source = "MyMemory".into();
        let warnings = apply_metadata_text(&mut game, offline());
        assert!(warnings.iter().any(|warning| warning.contains("offline")));
        assert_eq!(game.description, "之前的中文介绍。");
        assert_eq!(game.description_original, "Earlier original.");
        assert_eq!(game.translation_source, "MyMemory");

        let chinese = LocalizedMetadata::offline(
            candidate("来源自带的中文。", &[("School", None)]),
            "offline".into(),
        );
        assert!(apply_metadata_text(&mut game, chinese).is_empty());
        assert_eq!(game.description, "来源自带的中文。");
        assert!(game.description_original.is_empty());
        assert_eq!(game.translation_source, "内置标签词库");
    }

    #[test]
    fn urls_and_symbol_only_paragraphs_are_preserved_without_requests() {
        let temp = TestDir::new("translation-symbols");
        let (endpoint, listener) = unused_endpoint();
        let description =
            "https://vndb.org/v123\n...\n[url=https://example.com]https://example.com[/url]";
        let mut client = test_client(temp.path(), endpoint);
        let localized = client.localize(candidate(description, &[]));
        assert_eq!(
            localized.candidate.description,
            "https://vndb.org/v123\n...\nhttps://example.com"
        );
        assert!(localized.warnings.is_empty());
        drop(client);
        assert_no_request(&listener);
    }

    #[test]
    fn english_prose_with_a_cjk_proper_name_is_translated() {
        let temp = TestDir::new("translation-quota");
        let (endpoint, server) = translation_server(vec![StubReply::Json(translation_body(
            "在樱町遇见阿斯特。",
        ))]);
        let mut client = test_client(temp.path(), endpoint);
        let description = "Meet 桜 in the town of Aster.";
        let result = client.localize(candidate(description, &[]));
        assert_eq!(server.join().unwrap().len(), 1);
        assert_eq!(result.candidate.description, "在樱町遇见阿斯特。");
        assert_eq!(result.description_original, description);
        assert!(result.warnings.is_empty());
        assert_eq!(source_language(description), Some("en"));
    }

    #[test]
    fn versioned_cache_is_reused_and_ignores_old_keys() {
        let temp = TestDir::new("translation-cache");
        let description = "A story about friendship.";
        let old_key = format!("en:{:x}", Sha256::digest(description.as_bytes()));
        fs::write(
            temp.path().join("translation-cache.zh-CN.json"),
            serde_json::to_vec(&serde_json::json!({old_key: "INVALID LANGUAGE PAIR"})).unwrap(),
        )
        .unwrap();
        let (endpoint, server) =
            translation_server(vec![StubReply::Json(translation_body("关于友谊的故事"))]);
        let mut client = test_client(temp.path(), endpoint);
        let first = client.localize(candidate(description, &[]));
        assert_eq!(server.join().unwrap().len(), 1);
        assert_eq!(first.candidate.description, "关于友谊的故事");
        assert!(client.cache.keys().any(|key| key.starts_with("v2:")));

        let (offline_endpoint, listener) = unused_endpoint();
        let mut cached = test_client(temp.path(), offline_endpoint);
        let second = cached.localize(candidate(description, &[]));
        assert_eq!(second.candidate.description, first.candidate.description);
        assert_eq!(second.description_original, description);
        assert!(second.warnings.is_empty());
        drop(cached);
        assert_no_request(&listener);
    }

    #[test]
    fn quota_failure_is_not_applied_or_cached_as_translation() {
        let temp = TestDir::new("translation-quota");
        let (endpoint, server) = translation_server(vec![StubReply::Json(serde_json::json!({
            "responseStatus": 403,
            "quotaFinished": true,
            "responseData": {},
            "responseDetails": "usage limit"
        }))]);
        let description = "A story about friendship.";
        let mut client = test_client(temp.path(), endpoint);
        let result = client.localize(candidate(description, &[("Yuri", None)]));
        assert_eq!(server.join().unwrap().len(), 1);
        assert_eq!(result.candidate.description, description);
        assert_eq!(result.description_original, description);
        assert_eq!(result.candidate.tags[0].name, "百合");
        assert_eq!(result.translation_source, "内置标签词库");
        assert_eq!(result.warnings.len(), 1);
        assert!(result.warnings[0].contains("额度"));
        assert!(!result.candidate.description.contains("额度"));
        assert!(client.cache.is_empty());
    }

    #[test]
    fn network_error_preserves_description_without_inserting_error_text() {
        let temp = TestDir::new("translation-network-error");
        let (endpoint, listener) = unused_endpoint();
        drop(listener);
        let description = "A story about friendship.";
        let mut client = test_client(temp.path(), endpoint);
        let result = client.localize(candidate(description, &[("Underwater Archaeology", None)]));
        assert_eq!(result.candidate.description, description);
        assert!(result.description_incomplete);
        assert_eq!(result.description_original, description);
        assert_eq!(result.candidate.tags[0].name, "Underwater Archaeology");
        assert_eq!(result.translation_source, "");
        assert_eq!(result.warnings.len(), 1);
        assert!(result.warnings[0].contains("部分未完成"));
        assert!(!result.warnings[0].contains("?q="));
        assert!(client.cache.is_empty());
        let mut game = Game::imported("Title".into(), String::new(), String::new());
        game.description = "自写介绍。".into();
        let warnings = apply_metadata_text(&mut game, result);
        assert!(warnings
            .iter()
            .any(|warning| warning.contains("保留已有介绍")));
        assert_eq!(game.description, "自写介绍。");
        assert!(game.description_original.is_empty());
        assert!(game.translation_source.is_empty());
    }

    #[test]
    fn chunks_preserve_spaces_and_utf8_boundaries() {
        let spaced = "word ".repeat(120);
        let japanese = "あいうえお".repeat(200);
        let long_word = "x".repeat(1200);
        for text in [&spaced, &japanese, &long_word] {
            let chunks = translation_chunks(text);
            assert!(chunks.len() > 1);
            assert!(chunks
                .iter()
                .all(|chunk| chunk.text.len() <= MAX_SEGMENT_BYTES));
            let reconstructed = chunks
                .iter()
                .map(|chunk| format!("{}{}", chunk.text, chunk.trailing))
                .collect::<String>();
            assert_eq!(&reconstructed, text);
        }

        let temp = TestDir::new("translation-chunk-spaces");
        let (endpoint, server) = translation_server(vec![
            StubReply::Json(translation_body("中文")),
            StubReply::Json(translation_body("译文")),
        ]);
        let mut client = test_client(temp.path(), endpoint);
        let result = client.localize(candidate(&spaced, &[]));
        assert_eq!(server.join().unwrap().len(), 2);
        assert_eq!(result.candidate.description, "中文 译文 ");
    }

    #[test]
    fn invalid_response_is_not_cached_or_used_as_translation() {
        let temp = TestDir::new("translation-invalid");
        let (endpoint, server) = translation_server(vec![StubReply::Json(translation_body(
            "INVALID LANGUAGE PAIR",
        ))]);
        let description = "A story about friendship.";
        let mut client = test_client(temp.path(), endpoint);
        let result = client.localize(candidate(description, &[]));
        assert_eq!(server.join().unwrap().len(), 1);
        assert_eq!(result.candidate.description, description);
        assert!(result.warnings[0].contains("有效中文译文"));
        assert!(client.cache.is_empty());
    }

    #[test]
    fn cached_or_offline_metadata_does_not_rewrite_translation_cache() {
        let temp = TestDir::new("translation-read-only");
        let description = "A story about friendship.";
        let cache_file = temp.path().join("translation-cache.zh-CN.json");
        let bytes = serde_json::to_vec_pretty(
            &serde_json::json!({ cache_key("en", description): "关于友谊的故事" }),
        )
        .unwrap();
        fs::write(&cache_file, &bytes).unwrap();
        let (endpoint, listener) = unused_endpoint();
        let mut client = test_client(temp.path(), endpoint);
        let result = client.localize(candidate(description, &[]));
        assert_eq!(result.candidate.description, "关于友谊的故事");
        client.localize(candidate("中文介绍。", &[("School", None)]));
        assert_eq!(fs::read(&cache_file).unwrap(), bytes);
        assert!(client.pending_cache.is_empty());
        drop(client);
        assert_no_request(&listener);
    }

    #[test]
    fn stale_translation_client_merges_only_its_new_entries() {
        let temp = TestDir::new("translation-merge");
        let cache_file = temp.path().join("translation-cache.zh-CN.json");
        let shared_key = cache_key("en", "Shared description.");
        fs::write(
            &cache_file,
            serde_json::to_vec(&serde_json::json!({shared_key.clone(): "旧译文"})).unwrap(),
        )
        .unwrap();
        let (endpoint, listener) = unused_endpoint();
        let mut client = test_client(temp.path(), endpoint);
        fs::write(
            &cache_file,
            serde_json::to_vec(&serde_json::json!({shared_key.clone(): "更新译文"})).unwrap(),
        )
        .unwrap();
        let new_key = cache_key("en", "New description.");
        client.cache.insert(new_key.clone(), "新译文".into());
        client
            .pending_cache
            .insert(new_key.clone(), "新译文".into());
        client.persist_cache();
        let merged = read_cache(&cache_file);
        assert_eq!(merged[&shared_key], "更新译文");
        assert_eq!(merged[&new_key], "新译文");
        assert!(client.pending_cache.is_empty());
        drop(client);
        assert_no_request(&listener);
    }

    #[test]
    fn untranslated_prose_with_a_cjk_name_is_not_reported_as_chinese() {
        let temp = TestDir::new("translation-unchanged");
        let description = "Meet 桜 in the town of Aster.";
        let (endpoint, server) =
            translation_server(vec![StubReply::Json(translation_body(description))]);
        let mut client = test_client(temp.path(), endpoint);
        let result = client.localize(candidate(description, &[]));
        assert_eq!(server.join().unwrap().len(), 1);
        assert_eq!(result.candidate.description, description);
        assert_eq!(result.description_original, description);
        assert!(result.translation_source.is_empty());
        assert_eq!(result.warnings.len(), 1);
        assert!(client.cache.is_empty());
    }

    #[test]
    fn markup_and_language_detection_keep_source_terms() {
        assert_eq!(
            plain_text("[b]Story[/b]\n[url=https://vndb.org]Source[/url] &amp; more"),
            "Story\nSource & more"
        );
        assert_eq!(
            plain_text("  A [summer] story <b>in town</b> [unfinished  "),
            "  A [summer] story in town [unfinished  "
        );
        assert_eq!(glossary().get("coming of age").unwrap(), "青春成长");
        assert_eq!(source_language("一段关于 friendship 的故事。"), None);
        assert_eq!(source_language("A story about friendship."), Some("en"));
        assert_eq!(
            source_language("A story about friendship in a town called 桜町."),
            Some("en")
        );
        assert_eq!(source_language("Meet 桜."), Some("en"));
        assert_eq!(source_language("青春の物語"), Some("ja"));
    }
}
