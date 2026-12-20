use reqwest::blocking::Client;
use reqwest::header::USER_AGENT;
use semver::Version;
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const GITHUB_REPO: &str = "Regirako/Regirako-essencial-pack";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current: String,
    pub latest: Option<String>,
    pub has_update: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<bool>,
}

fn parse_loose_semver(raw: &str) -> Option<Version> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    if let Ok(v) = Version::parse(trimmed) {
        return Some(v);
    }
    let parts: Vec<&str> = trimmed.split('.').collect();
    match parts.len() {
        1 => Version::parse(&format!("{}.0.0", parts[0])).ok(),
        2 => Version::parse(&format!("{}.{}.0", parts[0], parts[1])).ok(),
        _ => None,
    }
}

pub fn check_update() -> UpdateInfo {
    let fallback = || UpdateInfo {
        current: CURRENT_VERSION.to_string(),
        latest: None,
        has_update: false,
        url: None,
        error: Some(true),
    };

    let Ok(client) = Client::builder()
        .timeout(Duration::from_secs(8))
        .use_native_tls()
        .build()
    else {
        return fallback();
    };

    let api_url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases/latest");
    let Ok(resp) = client.get(&api_url).header(USER_AGENT, "Regirako").send() else {
        return fallback();
    };

    if !resp.status().is_success() {
        return fallback();
    }

    let Ok(json) = resp.json::<Value>() else {
        return fallback();
    };

    let tag = json["tag_name"].as_str().unwrap_or("");
    let latest_clean = tag.trim().trim_start_matches(['v', 'V']).to_string();
    let html_url = json["html_url"].as_str().map(|s| s.to_string());

    let has_update = match (
        parse_loose_semver(&latest_clean),
        parse_loose_semver(CURRENT_VERSION),
    ) {
        (Some(latest_v), Some(curr_v)) => latest_v > curr_v,
        _ => false,
    };

    UpdateInfo {
        current: CURRENT_VERSION.to_string(),
        latest: if latest_clean.is_empty() {
            None
        } else {
            Some(latest_clean)
        },
        has_update,
        url: html_url,
        error: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_tags_correctly() {
        let cur = parse_loose_semver("1.0.0").unwrap();
        let next = parse_loose_semver("v1.1.0").unwrap();
        let same = parse_loose_semver("v1.0.0").unwrap();
        assert!(next > cur);
        assert!(!(same > cur));
    }
}
