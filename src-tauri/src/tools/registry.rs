use super::{parse_manifest, validate_launch, Tool};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, File},
    io,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ToolRoot {
    pub path: PathBuf,
    pub source: &'static str,
}

// Discovery and revalidation must use exactly the same precedence. An action
// rechecks only its winner's bytes, even in a large catalog.
fn discover(roots: &[ToolRoot], requested: Option<&str>) -> Vec<Tool> {
    let mut tools = Vec::new();
    let mut seen = HashSet::new();
    for root in roots {
        let Ok(entries) = fs::read_dir(&root.path) else {
            continue;
        };
        let mut directories = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect::<Vec<_>>();
        directories.sort();
        for dir in directories {
            let Some(mut tool) = parse_manifest(&dir, root.source) else {
                continue;
            };
            if requested.is_some_and(|id| id != tool.id) || !seen.insert(tool.id.clone()) {
                continue;
            }
            if tool.available {
                match revision(&tool) {
                    Ok(value) => tool.revision = value,
                    Err(reason) => {
                        tool.available = false;
                        tool.missing.push(reason);
                    }
                }
            }
            tools.push(tool);
            if requested.is_some() {
                return tools;
            }
        }
    }
    tools.sort_by(|a, b| (&a.category, &a.name, &a.id).cmp(&(&b.category, &b.name, &b.id)));
    tools
}

fn revision(tool: &Tool) -> Result<String, String> {
    let (program, work) = validate_launch(tool)?;
    let canonical = |path: &Path| {
        path.canonicalize()
            .map_err(|error| format!("无法确认工具路径 {}: {error}", path.display()))
    };
    let executable = canonical(&program)?;
    // Include the hidden launch option and canonical targets. A manifest edit,
    // directory redirection or in-place binary upgrade invalidates an old card.
    let descriptor = serde_json::to_vec(&(
        tool,
        tool.local_temp,
        canonical(Path::new(&tool.dir))?,
        &executable,
        canonical(&work)?,
    ))
    .map_err(|error| format!("工具信息无法序列化: {error}"))?;
    let mut hash = Sha256::new();
    hash.update(descriptor);
    File::open(executable)
        .and_then(|mut file| io::copy(&mut file, &mut hash))
        .map_err(|error| format!("无法核对程序文件 {}: {error}", program.display()))?;
    Ok(format!("{:x}", hash.finalize()))
}

pub(crate) fn scan(roots: &[ToolRoot]) -> Vec<Tool> {
    discover(roots, None)
}

pub(crate) fn resolve(roots: &[ToolRoot], id: &str, revision: &str) -> Result<Tool, String> {
    discover(roots, Some(id))
        .into_iter()
        .next()
        .filter(|tool| tool.available && !revision.is_empty() && tool.revision == revision)
        .ok_or_else(|| format!("工具 {id} 的来源、版本或文件已变化，请重新扫描后再操作。"))
}
