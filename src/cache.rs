use std::{
    env, fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use crate::github::Issue;

const CACHE_DIR_NAME: &str = "issue-triage";

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct IssueCache {
    pub repo: String,
    pub fetched_at: String,
    pub limit: u32,
    pub issues: Vec<Issue>,
}

impl IssueCache {
    pub fn new(repo: String, limit: u32, issues: Vec<Issue>) -> Self {
        Self {
            repo,
            fetched_at: current_timestamp(),
            limit,
            issues,
        }
    }
}

pub fn read(repo: &str) -> Result<Option<IssueCache>, CacheError> {
    let path = cache_file_path(repo)?;
    if !path.exists() {
        return Ok(None);
    }

    let contents = fs::read_to_string(&path).map_err(|source| CacheError::Read { path, source })?;
    let cache =
        serde_json::from_str(&contents).map_err(|source| CacheError::Parse { path, source })?;

    Ok(Some(cache))
}

pub fn write(repo: &str, cache: &IssueCache) -> Result<PathBuf, CacheError> {
    let path = cache_file_path(repo)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| CacheError::CreateDir {
            path: parent.to_path_buf(),
            source,
        })?;
    }

    let contents =
        serde_json::to_string_pretty(cache).map_err(|source| CacheError::Serialize { source })?;
    fs::write(&path, contents).map_err(|source| CacheError::Write {
        path: path.clone(),
        source,
    })?;

    Ok(path)
}

pub fn cache_file_path(repo: &str) -> Result<PathBuf, CacheError> {
    let (owner, repo_name) = repo
        .split_once('/')
        .ok_or_else(|| CacheError::InvalidRepo(repo.to_string()))?;

    Ok(cache_dir().join(format!(
        "{}__{}.json",
        sanitize_component(owner),
        sanitize_component(repo_name)
    )))
}

fn cache_dir() -> PathBuf {
    if let Ok(home) = env::var("HOME") {
        #[cfg(target_os = "macos")]
        {
            return Path::new(&home)
                .join("Library")
                .join("Caches")
                .join(CACHE_DIR_NAME);
        }

        #[cfg(not(target_os = "macos"))]
        if let Ok(xdg_cache_home) = env::var("XDG_CACHE_HOME") {
            return Path::new(&xdg_cache_home).join(CACHE_DIR_NAME);
        } else {
            return Path::new(&home).join(".cache").join(CACHE_DIR_NAME);
        }
    }

    env::temp_dir().join(CACHE_DIR_NAME)
}

fn sanitize_component(component: &str) -> String {
    component
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn current_timestamp() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default();

    seconds.to_string()
}

#[derive(Debug)]
pub enum CacheError {
    InvalidRepo(String),
    CreateDir {
        path: PathBuf,
        source: io::Error,
    },
    Read {
        path: PathBuf,
        source: io::Error,
    },
    Write {
        path: PathBuf,
        source: io::Error,
    },
    Parse {
        path: PathBuf,
        source: serde_json::Error,
    },
    Serialize {
        source: serde_json::Error,
    },
}

impl std::fmt::Display for CacheError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CacheError::InvalidRepo(repo) => {
                write!(f, "invalid repo format for cache path, expected owner/repo: {repo}")
            }
            CacheError::CreateDir { path, source } => {
                write!(f, "failed to create cache directory {}: {source}", path.display())
            }
            CacheError::Read { path, source } => {
                write!(f, "failed to read cache {}: {source}", path.display())
            }
            CacheError::Write { path, source } => {
                write!(f, "failed to write cache {}: {source}", path.display())
            }
            CacheError::Parse { path, source } => {
                write!(f, "failed to parse cache {}: {source}", path.display())
            }
            CacheError::Serialize { source } => write!(f, "failed to serialize cache: {source}"),
        }
    }
}

impl std::error::Error for CacheError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_file_path_uses_owner_repo_json_name() {
        let path = cache_file_path("owner/repo").expect("valid cache path");

        assert!(path.ends_with("owner__repo.json"));
    }

    #[test]
    fn cache_file_path_sanitizes_repo_components() {
        let path = cache_file_path("owner name/repo/name").expect("valid cache path");

        assert!(path.ends_with("owner_name__repo_name.json"));
    }
}
