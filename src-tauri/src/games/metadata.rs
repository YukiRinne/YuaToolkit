use super::{
    art::{ArtManager, MAX_REMOTE_IMAGE_BYTES},
    model::{GameTag, MetadataCandidate},
};
use reqwest::{
    blocking::{Client, Response},
    redirect::Policy,
    Url,
};
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Value};
use std::{collections::HashSet, io::Read, time::Duration};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(6);
const MAX_JSON_BYTES: usize = 3 * 1024 * 1024;
const SEARCH_RESULTS: usize = 8;
const USER_AGENT: &str = "YuaToolkit/0.2.0 (local desktop game library)";
const VNDB_FIELDS: &str = "id,title,alttitle,aliases,titles.lang,titles.title,titles.latin,titles.main,description,released,developers.name,tags.name,tags.rating,tags.category,tags.spoiler,tags.lie,image.url,screenshots.url,rating";

pub(crate) struct MetadataClient {
    client: Client,
}

impl MetadataClient {
    pub(crate) fn new() -> Result<Self, String> {
        let client = Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .user_agent(USER_AGENT)
            .redirect(Policy::custom(|attempt| {
                if attempt.previous().len() >= 5 || !is_allowed_provider_url(attempt.url()) {
                    attempt.stop()
                } else {
                    attempt.follow()
                }
            }))
            .build()
            .map_err(|error| format!("创建元数据 HTTP 客户端失败: {error}"))?;
        Ok(Self { client })
    }

    pub(crate) fn search(
        &self,
        query: &str,
        source: &str,
    ) -> Result<Vec<MetadataCandidate>, String> {
        let query = query.trim();
        if query.is_empty() {
            return Err("请输入要搜索的游戏名称".to_string());
        }
        match source {
            "vndb" => self.search_vndb(query),
            "bangumi" => self.search_bangumi(query),
            "all" => {
                let mut candidates = Vec::new();
                let mut failures = Vec::new();
                let (vndb, bangumi) = std::thread::scope(|scope| {
                    let vndb = scope.spawn(|| self.search_vndb(query));
                    let bangumi = self.search_bangumi(query);
                    (
                        vndb.join()
                            .unwrap_or_else(|_| Err("VNDB 查询任务失败".to_string())),
                        bangumi,
                    )
                });
                match vndb {
                    Ok(items) => candidates.extend(items),
                    Err(error) => failures.push(format!("VNDB: {error}")),
                }
                match bangumi {
                    Ok(items) => candidates.extend(items),
                    Err(error) => failures.push(format!("Bangumi: {error}")),
                }
                if candidates.is_empty() && !failures.is_empty() {
                    return Err(format!("元数据查询失败: {}", failures.join("；")));
                }
                if !failures.is_empty() {
                    eprintln!("[YuaToolkit] 元数据部分来源不可用: {}", failures.join("；"));
                }
                Ok(candidates)
            }
            other => Err(format!("不支持的元数据来源: {other}")),
        }
    }

    pub(crate) fn search_import(
        &self,
        queries: &[String],
    ) -> Result<Vec<MetadataCandidate>, String> {
        let mut failures = Vec::new();
        let mut succeeded = false;
        for query in queries.iter().take(3) {
            match self.search(query, "all") {
                Ok(items) => {
                    succeeded = true;
                    let mut seen = HashSet::new();
                    let mut items: Vec<_> = items
                        .into_iter()
                        .filter(|item| {
                            !item.title.trim().is_empty()
                                && seen.insert((item.source.clone(), item.source_id.clone()))
                        })
                        .collect();
                    // A source popularity score is not a match score. Preserve all distinct results.
                    items.sort_by_key(|item| if item.source == "bangumi" { 0 } else { 1 });
                    if !items.is_empty() {
                        return Ok(items);
                    }
                }
                Err(error) => failures.push(error),
            }
        }
        if succeeded || queries.is_empty() {
            Ok(Vec::new())
        } else {
            Err(failures.join("；"))
        }
    }

    pub(crate) fn fetch_candidate(
        &self,
        source: &str,
        source_id: &str,
    ) -> Result<MetadataCandidate, String> {
        match source {
            "vndb" => self.fetch_vndb(source_id),
            "bangumi" => self.fetch_bangumi(source_id),
            other => Err(format!("不支持的元数据来源: {other}")),
        }
    }

    pub(crate) fn download_image(
        &self,
        url: &str,
        game_id: &str,
        kind: &str,
        art: &ArtManager,
    ) -> Result<String, String> {
        let parsed = Url::parse(url).map_err(|error| format!("图片地址无效: {error}"))?;
        if !is_allowed_provider_url(&parsed) {
            return Err(format!("拒绝从非官方元数据图片域名下载: {url}"));
        }
        let response = self
            .client
            .get(parsed)
            .send()
            .map_err(|error| format!("下载{kind}图片失败: {error}"))?;
        if !response.status().is_success() {
            return Err(format!(
                "下载{kind}图片失败: HTTP {}",
                response.status().as_u16()
            ));
        }
        if let Some(length) = response.content_length() {
            if length > MAX_REMOTE_IMAGE_BYTES as u64 {
                return Err(format!(
                    "下载的{kind}图片超过 {} MB 上限",
                    MAX_REMOTE_IMAGE_BYTES / 1024 / 1024
                ));
            }
        }
        let bytes = read_limited(response, MAX_REMOTE_IMAGE_BYTES)
            .map_err(|error| format!("读取{kind}图片失败: {error}"))?;
        art.cache_bytes(&bytes, game_id, kind)
    }

    fn search_vndb(&self, query: &str) -> Result<Vec<MetadataCandidate>, String> {
        let body = json!({
            "filters": ["search", "=", query],
            "fields": VNDB_FIELDS,
            "sort": "searchrank",
            "results": SEARCH_RESULTS,
        });
        let response: VndbResponse =
            self.post_json("https://api.vndb.org/kana/vn", &body, "VNDB")?;
        Ok(response.results.into_iter().map(vndb_candidate).collect())
    }

    fn fetch_vndb(&self, source_id: &str) -> Result<MetadataCandidate, String> {
        if !source_id.starts_with('v')
            || !source_id[1..]
                .chars()
                .all(|character| character.is_ascii_digit())
        {
            return Err(format!("无效的 VNDB ID: {source_id}"));
        }
        let body = json!({
            "filters": ["id", "=", source_id],
            "fields": VNDB_FIELDS,
            "results": 1,
        });
        let response: VndbResponse =
            self.post_json("https://api.vndb.org/kana/vn", &body, "VNDB")?;
        response
            .results
            .into_iter()
            .next()
            .map(vndb_candidate)
            .ok_or_else(|| format!("VNDB 中找不到 {source_id}"))
    }

    fn search_bangumi(&self, query: &str) -> Result<Vec<MetadataCandidate>, String> {
        let body = json!({
            "keyword": query,
            "filter": {"type": [4]},
        });
        let response: BangumiSearchResponse = self.post_json(
            &format!("https://api.bgm.tv/v0/search/subjects?limit={SEARCH_RESULTS}&offset=0"),
            &body,
            "Bangumi",
        )?;
        Ok(response.data.into_iter().map(bangumi_candidate).collect())
    }

    fn fetch_bangumi(&self, source_id: &str) -> Result<MetadataCandidate, String> {
        let id: u64 = source_id
            .parse()
            .map_err(|_| format!("无效的 Bangumi ID: {source_id}"))?;
        let response = self
            .client
            .get(format!("https://api.bgm.tv/v0/subjects/{id}"))
            .send()
            .map_err(|error| format!("Bangumi 详情请求失败: {error}"))?;
        let subject = decode_json_response(response, "Bangumi")?;
        Ok(bangumi_candidate(subject))
    }

    fn post_json<T: DeserializeOwned>(
        &self,
        url: &str,
        body: &Value,
        provider: &str,
    ) -> Result<T, String> {
        let response = self
            .client
            .post(url)
            .json(body)
            .send()
            .map_err(|error| format!("{provider} 请求失败: {error}"))?;
        decode_json_response(response, provider)
    }
}

fn decode_json_response<T: DeserializeOwned>(
    response: Response,
    provider: &str,
) -> Result<T, String> {
    let status = response.status();
    if !status.is_success() {
        let detail = read_limited(response, 16 * 1024)
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .unwrap_or_default();
        let detail = detail.trim();
        return Err(if detail.is_empty() {
            format!("{provider} 返回 HTTP {}", status.as_u16())
        } else {
            format!(
                "{provider} 返回 HTTP {}: {}",
                status.as_u16(),
                truncate(detail, 400)
            )
        });
    }
    if let Some(length) = response.content_length() {
        if length > MAX_JSON_BYTES as u64 {
            return Err(format!("{provider} 响应超过大小上限"));
        }
    }
    let bytes = read_limited(response, MAX_JSON_BYTES)
        .map_err(|error| format!("读取 {provider} 响应失败: {error}"))?;
    serde_json::from_slice(&bytes).map_err(|error| format!("解析 {provider} 响应失败: {error}"))
}

fn read_limited(mut response: Response, limit: usize) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let read =
        std::io::Read::read_to_end(&mut response.by_ref().take((limit + 1) as u64), &mut bytes)
            .map_err(|error| error.to_string())?;
    if read > limit {
        return Err(format!("响应超过 {} 字节上限", limit));
    }
    Ok(bytes)
}

fn is_allowed_provider_url(url: &Url) -> bool {
    if url.scheme() != "https" {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    host == "vndb.org"
        || host.ends_with(".vndb.org")
        || host == "bgm.tv"
        || host.ends_with(".bgm.tv")
}

fn vndb_candidate(item: VndbVn) -> MetadataCandidate {
    let mut aliases = item.aliases;
    aliases.extend(
        item.titles
            .iter()
            .flat_map(|title| std::iter::once(title.title.clone()).chain(title.latin.clone())),
    );
    let title = item
        .titles
        .iter()
        .find(|title| title.lang == "zh-Hans" || title.lang == "zh-CN")
        .or_else(|| {
            item.titles
                .iter()
                .find(|title| title.lang == "zh-Hant" || title.lang == "zh-TW")
        })
        .map(|title| title.title.clone())
        .filter(|title| !title.trim().is_empty())
        .unwrap_or_else(|| item.title.clone());
    let original_title = item
        .titles
        .iter()
        .find(|title| title.main)
        .map(|title| title.title.clone())
        .filter(|title| !title.trim().is_empty())
        .or(item.alttitle.clone())
        .unwrap_or_else(|| item.title.clone());
    aliases.push(item.title.clone());
    let mut tags: Vec<(f64, GameTag)> = item
        .tags
        .into_iter()
        .filter(|tag| tag.spoiler == 0 && !tag.lie)
        .map(|tag| {
            (
                tag.rating.unwrap_or_default(),
                GameTag {
                    name: tag.name,
                    original: None,
                    source: Some("vndb".to_string()),
                },
            )
        })
        .collect();
    tags.sort_by(|left, right| {
        right
            .0
            .partial_cmp(&left.0)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let cover_url = item.image.and_then(|image| image.url).unwrap_or_default();
    let mut image_urls = Vec::new();
    if !cover_url.is_empty() {
        image_urls.push(cover_url.clone());
    }
    let screenshots: Vec<String> = item
        .screenshots
        .into_iter()
        .filter_map(|image| image.url)
        .collect();
    image_urls.extend(screenshots.iter().cloned());

    MetadataCandidate {
        source: "vndb".to_string(),
        source_id: item.id,
        title,
        original_title,
        description: item.description.unwrap_or_default(),
        developer: item
            .developers
            .into_iter()
            .map(|developer| developer.name)
            .collect::<Vec<_>>()
            .join(", "),
        release_date: item.released.unwrap_or_default(),
        cover_url,
        background_url: screenshots.first().cloned().unwrap_or_default(),
        tags: tags.into_iter().take(24).map(|(_, tag)| tag).collect(),
        image_urls,
        score: item.rating.map(|rating| rating / 10.0),
        aliases,
    }
}

fn bangumi_candidate(item: BangumiSubject) -> MetadataCandidate {
    let cover_url = [
        item.images.large,
        item.images.medium,
        item.images.common,
        item.images.small,
        Some(item.image),
    ]
    .into_iter()
    .flatten()
    .find(|url| !url.trim().is_empty())
    .unwrap_or_default();
    let original_title = item.name.clone();
    let title = if item.name_cn.trim().is_empty() {
        item.name.clone()
    } else {
        item.name_cn
    };
    let date = item.date.unwrap_or_default();
    let release_date = if date.trim().is_empty() {
        infobox_string(&item.infobox, &["发行日期", "发售日期", "开始日期"])
    } else {
        date
    };
    let developer = infobox_string(&item.infobox, &["开发", "开发商", "制作", "Developer"]);
    let tags = item
        .tags
        .into_iter()
        .take(24)
        .map(|tag| GameTag {
            name: tag.name,
            original: None,
            source: Some("bangumi".to_string()),
        })
        .collect();
    let image_urls = if cover_url.is_empty() {
        Vec::new()
    } else {
        vec![cover_url.clone()]
    };
    MetadataCandidate {
        source: "bangumi".to_string(),
        source_id: item.id.to_string(),
        title,
        original_title,
        description: item.summary,
        developer,
        release_date,
        cover_url,
        background_url: String::new(),
        tags,
        image_urls,
        score: item.rating.and_then(|rating| rating.score),
        aliases: vec![item.name],
    }
}

fn infobox_string(infobox: &[BangumiInfo], keys: &[&str]) -> String {
    let Some(value) = infobox
        .iter()
        .find(|entry| keys.iter().any(|key| entry.key.eq_ignore_ascii_case(key)))
        .map(|entry| &entry.value)
    else {
        return String::new();
    };
    match value {
        Value::String(text) => text.clone(),
        Value::Array(values) => values
            .iter()
            .filter_map(|value| {
                value.as_str().map(ToOwned::to_owned).or_else(|| {
                    value
                        .get("v")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned)
                })
            })
            .collect::<Vec<_>>()
            .join(", "),
        _ => String::new(),
    }
}

fn truncate(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        value.to_string()
    } else {
        value.chars().take(max_chars).collect::<String>() + "…"
    }
}

#[derive(Debug, Deserialize)]
struct VndbResponse {
    #[serde(default)]
    results: Vec<VndbVn>,
}

#[derive(Debug, Deserialize)]
struct VndbVn {
    id: String,
    title: String,
    #[serde(default)]
    alttitle: Option<String>,
    #[serde(default)]
    titles: Vec<VndbTitle>,
    #[serde(default)]
    aliases: Vec<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    released: Option<String>,
    #[serde(default)]
    developers: Vec<VndbDeveloper>,
    #[serde(default)]
    tags: Vec<VndbTag>,
    #[serde(default)]
    image: Option<VndbImage>,
    #[serde(default)]
    screenshots: Vec<VndbImage>,
    #[serde(default)]
    rating: Option<f64>,
}

#[derive(Debug, Deserialize)]
struct VndbTitle {
    lang: String,
    title: String,
    #[serde(default)]
    latin: Option<String>,
    #[serde(default)]
    main: bool,
}

#[derive(Debug, Deserialize)]
struct VndbDeveloper {
    name: String,
}

#[derive(Debug, Deserialize)]
struct VndbTag {
    name: String,
    #[serde(default)]
    rating: Option<f64>,
    #[serde(default)]
    spoiler: u8,
    #[serde(default)]
    lie: bool,
}

#[derive(Debug, Deserialize)]
struct VndbImage {
    #[serde(default)]
    url: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct BangumiSearchResponse {
    #[serde(default)]
    data: Vec<BangumiSubject>,
}

#[derive(Debug, Default, Deserialize)]
struct BangumiSubject {
    #[serde(default)]
    id: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    name_cn: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    date: Option<String>,
    #[serde(default)]
    images: BangumiImages,
    #[serde(default)]
    image: String,
    #[serde(default)]
    tags: Vec<BangumiTag>,
    #[serde(default)]
    infobox: Vec<BangumiInfo>,
    #[serde(default)]
    rating: Option<BangumiRating>,
}

#[derive(Debug, Default, Deserialize)]
struct BangumiImages {
    #[serde(default)]
    small: Option<String>,
    #[serde(default)]
    common: Option<String>,
    #[serde(default)]
    medium: Option<String>,
    #[serde(default)]
    large: Option<String>,
}

#[derive(Debug, Deserialize)]
struct BangumiTag {
    name: String,
}

#[derive(Debug, Deserialize)]
struct BangumiInfo {
    key: String,
    value: Value,
}

#[derive(Debug, Deserialize)]
struct BangumiRating {
    #[serde(default)]
    score: Option<f64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vndb_mapping_filters_spoilers_and_uses_screenshot_background() {
        let item: VndbVn = serde_json::from_value(json!({
            "id": "v11",
            "title": "Fate/stay night",
            "alttitle": null,
            "description": "A visual novel",
            "released": "2004-01-30",
            "developers": [{"name": "TYPE-MOON"}],
            "tags": [
                {"name": "ADV", "rating": 2.0, "spoiler": 0, "lie": false},
                {"name": "Hidden", "rating": 3.0, "spoiler": 1, "lie": false}
            ],
            "image": {"url": "https://t.vndb.org/cv/11/1.jpg"},
            "screenshots": [{"url": "https://t.vndb.org/sf/11/2.jpg"}],
            "rating": 82.0
        }))
        .unwrap();
        let candidate = vndb_candidate(item);
        assert_eq!(candidate.tags.len(), 1);
        assert_eq!(candidate.background_url, "https://t.vndb.org/sf/11/2.jpg");
        assert_eq!(candidate.score, Some(8.2));
    }

    #[test]
    fn bangumi_mapping_extracts_developer_and_prefers_chinese_title() {
        let item: BangumiSubject = serde_json::from_value(json!({
            "id": 935,
            "name": "Fate/stay night",
            "name_cn": "命运之夜",
            "summary": "summary",
            "date": "2004-01-30",
            "images": {"large": "https://lain.bgm.tv/pic/cover/l/a.jpg"},
            "image": "",
            "tags": [{"name": "Galgame"}],
            "infobox": [
                {"key": "开发", "value": "TYPE-MOON"},
                {"key": "平台", "value": [{"v": "PC"}]}
            ],
            "rating": {"score": 8.3}
        }))
        .unwrap();
        let candidate = bangumi_candidate(item);
        assert_eq!(candidate.title, "命运之夜");
        assert_eq!(candidate.original_title, "Fate/stay night");
        assert_eq!(candidate.developer, "TYPE-MOON");
        assert_eq!(candidate.cover_url, "https://lain.bgm.tv/pic/cover/l/a.jpg");
    }

    #[test]
    fn vndb_mapping_prefers_source_chinese_title_and_keeps_original_aliases() {
        let item: VndbVn = serde_json::from_value(json!({
            "id": "v1", "title": "Summer Pockets", "alttitle": "サマーポケッツ",
            "aliases": ["サマポケ"],
            "titles": [
                {"lang": "ja", "title": "サマーポケッツ", "latin": "Summer Pockets", "main": true},
                {"lang": "zh-Hant", "title": "夏日口袋 繁体", "main": false},
                {"lang": "zh-Hans", "title": "夏日口袋", "main": false}
            ]
        }))
        .unwrap();
        let candidate = vndb_candidate(item);
        assert_eq!(candidate.title, "夏日口袋");
        assert_eq!(candidate.original_title, "サマーポケッツ");
        assert!(candidate.aliases.contains(&"Summer Pockets".to_string()));
        assert!(candidate.aliases.contains(&"サマポケ".to_string()));
    }

    #[test]
    fn bangumi_search_accepts_unreleased_games_with_null_dates() {
        let response: BangumiSearchResponse = serde_json::from_value(json!({
            "data": [
                {"id": 175526, "name": "蒼の彼方のフォーリズム ZWEI", "date": null},
                {"id": 11, "name": "Released game", "date": "2024-01-01"},
                {
                    "id": 12,
                    "name": "Infobox date",
                    "date": null,
                    "infobox": [{"key": "发售日期", "value": "2025-01-01"}]
                }
            ]
        }))
        .unwrap();
        let candidates: Vec<_> = response.data.into_iter().map(bangumi_candidate).collect();
        assert_eq!(candidates.len(), 3);
        assert!(candidates[0].release_date.is_empty());
        assert_eq!(candidates[1].release_date, "2024-01-01");
        assert_eq!(candidates[2].release_date, "2025-01-01");
    }

    #[test]
    fn remote_image_downloads_only_allow_official_https_hosts() {
        assert!(is_allowed_provider_url(
            &Url::parse("https://t.vndb.org/cv/1.jpg").unwrap()
        ));
        assert!(is_allowed_provider_url(
            &Url::parse("https://lain.bgm.tv/pic/a.jpg").unwrap()
        ));
        assert!(!is_allowed_provider_url(
            &Url::parse("http://t.vndb.org/cv/1.jpg").unwrap()
        ));
        assert!(!is_allowed_provider_url(
            &Url::parse("https://127.0.0.1/image.jpg").unwrap()
        ));
    }
}
