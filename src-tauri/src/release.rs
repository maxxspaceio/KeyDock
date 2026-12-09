use std::path::{Path, PathBuf};

use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseInfo {
    /// github | file | url
    pub kind: String,
    pub version: String,
    pub asset_name: String,
    pub size: u64,
    pub download_url: String,
    pub page_url: String,
    pub is_local: bool,
    pub sha256_url: Option<String>,
}

#[derive(Debug, PartialEq)]
pub enum GitHubRef {
    Repo {
        owner: String,
        repo: String,
        tag: Option<String>,
    },
    /// 直接指向 release 资源文件的 URL，按普通下载处理。
    Asset(String),
}

fn strip_scheme(value: &str) -> &str {
    let lower = value.to_ascii_lowercase();
    for prefix in ["https://", "http://"] {
        if lower.starts_with(prefix) {
            return &value[prefix.len()..];
        }
    }
    value
}

pub fn parse_github_ref(raw: &str) -> Result<GitHubRef, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("安装来源为空".into());
    }
    let without_scheme = strip_scheme(trimmed);
    let without_www = without_scheme
        .strip_prefix("www.")
        .unwrap_or(without_scheme);

    let is_github_host = without_www
        .to_ascii_lowercase()
        .starts_with("github.com/")
        || without_www
            .to_ascii_lowercase()
            .starts_with("api.github.com/");

    let path = if is_github_host {
        let (_, rest) = without_www.split_once('/').unwrap_or(("", ""));
        rest
    } else if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return Ok(GitHubRef::Asset(trimmed.to_string()));
    } else {
        without_www
    };

    let mut segments: Vec<&str> = path
        .split(['/', '#'])
        .filter(|s| !s.is_empty())
        .collect();
    if segments.first() == Some(&"repos") {
        segments.remove(0);
    }
    if segments.len() < 2 {
        return Err("无法识别的 GitHub 地址，请填写仓库或 Release 链接".into());
    }

    let owner = segments[0].to_string();
    let repo = segments[1].trim_end_matches(".git").to_string();

    if segments.len() >= 4 && segments[2] == "releases" && segments[3] == "download" {
        return Ok(GitHubRef::Asset(trimmed.to_string()));
    }

    let mut tag = None;
    if let Some(index) = segments
        .iter()
        .position(|s| *s == "tag" || *s == "tags")
    {
        if let Some(value) = segments.get(index + 1) {
            tag = Some((*value).to_string());
        }
    }

    Ok(GitHubRef::Repo { owner, repo, tag })
}

fn score_asset(name: &str) -> Option<i32> {
    let lower = name.to_ascii_lowercase();
    if [".sig", ".sha256", ".sha512", ".blockmap", ".txt", ".json"]
        .iter()
        .any(|ext| lower.ends_with(ext))
    {
        return None;
    }
    let mut score = if lower.ends_with(".exe") {
        50
    } else if lower.ends_with(".msi") {
        45
    } else if lower.ends_with(".msix") {
        40
    } else {
        return None;
    };
    if lower.contains("x64") || lower.contains("x86_64") || lower.contains("amd64") {
        score += 20;
    }
    if lower.contains("arm64") || lower.contains("aarch64") {
        score -= 60;
    }
    if lower.contains("x86") && !lower.contains("x86_64") {
        score -= 10;
    }
    if lower.contains("setup") || lower.contains("install") {
        score += 10;
    }
    if lower.contains("portable") {
        score -= 5;
    }
    Some(score)
}

async fn github_json(client: &reqwest::Client, url: &str) -> Result<serde_json::Value, String> {
    let response = client
        .get(url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "KeyDock")
        .send()
        .await
        .map_err(|e| format!("连接 GitHub 失败：{e}"))?;
    let status = response.status();
    if !status.is_success() {
        if status.as_u16() == 404 {
            return Err("GitHub 上找不到该 Release（仓库不存在，或 Release 未公开）".into());
        }
        if status.as_u16() == 403 {
            return Err("GitHub API 请求频率受限（每小时 60 次），请稍后重试".into());
        }
        return Err(format!("GitHub 返回错误：HTTP {}", status.as_u16()));
    }
    response
        .json::<serde_json::Value>()
        .await
        .map_err(|e| format!("解析 GitHub 响应失败：{e}"))
}

fn find_sha256_url(assets: &[serde_json::Value], asset_name: &str) -> Option<String> {
    for extension in [".sha256", ".sha256sum"] {
        let expected = format!("{asset_name}{extension}");
        if let Some(asset) = assets.iter().find(|asset| {
            asset
                .get("name")
                .and_then(|value| value.as_str())
                .map(|name| name.eq_ignore_ascii_case(&expected))
                .unwrap_or(false)
        }) {
            if let Some(url) = asset
                .get("browser_download_url")
                .and_then(|value| value.as_str())
                .filter(|url| !url.is_empty())
            {
                return Some(url.to_string());
            }
        }
    }
    None
}

pub async fn resolve_github(
    client: &reqwest::Client,
    reference: &GitHubRef,
) -> Result<ReleaseInfo, String> {
    let (owner, repo, tag) = match reference {
        GitHubRef::Repo { owner, repo, tag } => (owner, repo, tag),
        GitHubRef::Asset(url) => {
            let name = url
                .split('?')
                .next()
                .and_then(|u| u.rsplit('/').next())
                .unwrap_or("installer")
                .to_string();
            return Ok(ReleaseInfo {
                kind: "url".into(),
                version: String::new(),
                asset_name: name,
                size: 0,
                download_url: url.clone(),
                page_url: url.clone(),
                is_local: false,
                sha256_url: None,
            });
        }
    };

    let api = match tag {
        Some(tag) => format!("https://api.github.com/repos/{owner}/{repo}/releases/tags/{tag}"),
        None => format!("https://api.github.com/repos/{owner}/{repo}/releases/latest"),
    };
    let release = github_json(client, &api).await?;

    let version = release
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let page_url = release
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();

    let assets = release
        .get("assets")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut best: Option<(i32, String, u64, String)> = None;
    for asset in &assets {
        let name = asset
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let Some(score) = score_asset(&name) else {
            continue;
        };
        let size = asset.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
        let url = asset
            .get("browser_download_url")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        if url.is_empty() {
            continue;
        }
        let replace = match &best {
            None => true,
            Some((best_score, _, best_size, _)) => {
                score > *best_score || (score == *best_score && size < *best_size)
            }
        };
        if replace {
            best = Some((score, name, size, url));
        }
    }

    let Some((_, asset_name, size, download_url)) = best else {
        return Err(
            "该 Release 没有可自动安装的 Windows 安装包（.exe / .msi），请手动下载".into(),
        );
    };

    let sha256_url = find_sha256_url(&assets, &asset_name);
    Ok(ReleaseInfo {
        kind: "github".into(),
        version,
        asset_name,
        size,
        download_url,
        page_url,
        is_local: false,
        sha256_url,
    })
}

pub fn resolve_local(path: &str) -> Result<ReleaseInfo, String> {
    let file = Path::new(path.trim());
    if !file.is_file() {
        return Err(format!("安装包不存在：{}", file.display()));
    }
    let size = std::fs::metadata(file).map(|m| m.len()).unwrap_or(0);
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "installer".into());
    Ok(ReleaseInfo {
        kind: "file".into(),
        version: String::new(),
        asset_name: name,
        size,
        download_url: file.to_string_lossy().to_string(),
        page_url: String::new(),
        is_local: true,
        sha256_url: None,
    })
}

pub fn resolve_direct_url(url: &str) -> ReleaseInfo {
    let name = url
        .split('?')
        .next()
        .and_then(|u| u.rsplit('/').next())
        .filter(|s| !s.is_empty())
        .unwrap_or("installer")
        .to_string();
    ReleaseInfo {
        kind: "url".into(),
        version: String::new(),
        asset_name: name,
        size: 0,
        download_url: url.to_string(),
        page_url: url.to_string(),
        is_local: false,
        sha256_url: None,
    }
}

pub fn is_newer_version(candidate: &str, current: &str) -> bool {
    let candidate = candidate.trim().trim_start_matches(['v', 'V']);
    let current = current.trim().trim_start_matches(['v', 'V']);
    match (
        semver::Version::parse(candidate),
        semver::Version::parse(current),
    ) {
        (Ok(candidate), Ok(current)) => candidate > current,
        _ => candidate != current,
    }
}

pub fn parse_sha256_checksum(raw: &str) -> Option<String> {
    let value = raw.split_whitespace().next()?;
    if value.len() == 64 && value.chars().all(|char| char.is_ascii_hexdigit()) {
        Some(value.to_ascii_lowercase())
    } else {
        None
    }
}

pub fn sanitize_file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "installer.exe".into()
    } else {
        cleaned
    }
}

pub fn destination_path(dir: &Path, app_id: &str, asset_name: &str) -> PathBuf {
    dir.join(format!(
        "{}-{}",
        sanitize_file_name(app_id),
        sanitize_file_name(asset_name)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_repo_url() {
        assert_eq!(
            parse_github_ref("https://github.com/MaxxSpace/HueCopy").unwrap(),
            GitHubRef::Repo {
                owner: "MaxxSpace".into(),
                repo: "HueCopy".into(),
                tag: None
            }
        );
    }

    #[test]
    fn parses_release_tag_url() {
        assert_eq!(
            parse_github_ref("github.com/MaxxSpace/HueCopy/releases/tag/v1.2.3").unwrap(),
            GitHubRef::Repo {
                owner: "MaxxSpace".into(),
                repo: "HueCopy".into(),
                tag: Some("v1.2.3".into())
            }
        );
    }

    #[test]
    fn parses_api_latest_url() {
        assert_eq!(
            parse_github_ref("https://api.github.com/repos/o/r/releases/latest").unwrap(),
            GitHubRef::Repo {
                owner: "o".into(),
                repo: "r".into(),
                tag: None
            }
        );
    }

    #[test]
    fn parses_api_tag_url() {
        assert_eq!(
            parse_github_ref("https://api.github.com/repos/o/r/releases/tags/v2.0.0").unwrap(),
            GitHubRef::Repo {
                owner: "o".into(),
                repo: "r".into(),
                tag: Some("v2.0.0".into())
            }
        );
    }

    #[test]
    fn treats_direct_download_as_asset() {
        assert!(matches!(
            parse_github_ref("https://github.com/o/r/releases/download/v1/app-setup.exe").unwrap(),
            GitHubRef::Asset(_)
        ));
    }

    #[test]
    fn prefers_x64_installer() {
        let x64 = score_asset("MyApp-1.0-x64-setup.exe").unwrap();
        let arm = score_asset("MyApp-1.0-arm64-setup.exe").unwrap();
        let portable = score_asset("MyApp-1.0-x64-portable.exe").unwrap();
        assert!(x64 > arm);
        assert!(x64 > portable);
        assert!(score_asset("MyApp-1.0.zip").is_none());
    }

    #[test]
    fn compares_release_versions() {
        assert!(is_newer_version("v0.0.3", "0.0.2"));
        assert!(is_newer_version("0.1.0", "0.0.9"));
        assert!(!is_newer_version("v0.0.2", "0.0.2"));
        assert!(!is_newer_version("0.0.1", "0.0.2"));
    }

    #[test]
    fn finds_matching_sha256_asset() {
        let assets = serde_json::json!([
            {"name": "app.exe.sha256sum", "browser_download_url": "sum"},
            {"name": "app.exe.sha256", "browser_download_url": "sha"},
            {"name": "other.exe.sha256", "browser_download_url": "other"}
        ]);
        let assets = assets.as_array().unwrap();
        assert_eq!(find_sha256_url(assets, "app.exe").as_deref(), Some("sha"));
        assert_eq!(find_sha256_url(assets, "other.exe").as_deref(), Some("other"));
        assert_eq!(find_sha256_url(assets, "missing.exe"), None);
    }

    #[test]
    fn parses_sha256_checksum_files() {
        let hash = "A".repeat(64);
        assert_eq!(
            parse_sha256_checksum(&format!("{hash}  KeyDock.exe")),
            Some("a".repeat(64))
        );
        assert_eq!(parse_sha256_checksum(&hash), Some("a".repeat(64)));
        assert_eq!(parse_sha256_checksum(&"a".repeat(63)), None);
        assert_eq!(parse_sha256_checksum(&"z".repeat(64)), None);
    }

    #[test]
    fn sanitizes_asset_names() {
        assert_eq!(sanitize_file_name("my app?.exe"), "my_app_.exe");
    }

    #[test]
    #[ignore = "需要网络访问 GitHub API"]
    fn resolves_real_github_release() {
        let client = reqwest::Client::builder()
            .user_agent("KeyDock")
            .build()
            .expect("client");
        let reference =
            parse_github_ref("https://github.com/jqlang/jq/releases/latest").expect("parse");
        let info = tauri::async_runtime::block_on(resolve_github(&client, &reference))
            .expect("resolve release");
        println!(
            "version={} asset={} size={}",
            info.version, info.asset_name, info.size
        );
        assert!(!info.asset_name.is_empty());
        assert!(info.download_url.starts_with("https://github.com/"));
    }
}
