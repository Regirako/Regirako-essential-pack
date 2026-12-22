use crate::installers::{build_http_client, download_file};
use crate::system::{is_real_pe_executable, CREATE_NO_WINDOW};
use reqwest::header::USER_AGENT;
use semver::Version;
use serde::Serialize;
use serde_json::Value;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const GITHUB_REPO: &str = "Regirako/Regirako-essential-pack";
const DEFAULT_PORTABLE_EXE_NAME: &str = "Regirako - Essential Pack.exe";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current: String,
    pub latest: Option<String>,
    pub has_update: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset_name: Option<String>,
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

fn pick_portable_exe_asset(assets: &[Value]) -> Option<(String, String)> {
    let exe_assets: Vec<(&str, &str, Option<&str>)> = assets
        .iter()
        .filter_map(|a| {
            let name = a["name"].as_str()?;
            let url = a["browser_download_url"].as_str()?;
            let label = a["label"].as_str();
            if name.to_lowercase().ends_with(".exe") {
                Some((url, name, label))
            } else {
                None
            }
        })
        .collect();

    if exe_assets.is_empty() {
        return None;
    }

    let (url, name, label) = exe_assets
        .iter()
        .find(|(_, name, label)| {
            let check = label.unwrap_or(name).to_lowercase();
            !check.contains("setup") && !check.contains("installer")
        })
        .copied()
        .unwrap_or(exe_assets[0]);

    // GitHub Releases replaces spaces in asset `name` with dots (e.g. `Regirako.-.Essential.Pack.exe`),
    // while `label` preserves the original spaced filename (`Regirako - Essential Pack.exe`).
    let preferred_name = match label {
        Some(lbl) if lbl.to_lowercase().ends_with(".exe") => lbl.to_string(),
        _ if name.contains(".-.") => DEFAULT_PORTABLE_EXE_NAME.to_string(),
        _ => name.to_string(),
    };

    Some((url.to_string(), preferred_name))
}

pub fn check_update() -> UpdateInfo {
    let fallback = || UpdateInfo {
        current: CURRENT_VERSION.to_string(),
        latest: None,
        has_update: false,
        url: None,
        asset_url: None,
        asset_name: None,
        error: Some(true),
    };

    let Ok(client) = build_http_client(8) else {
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
    let (asset_url, asset_name) = json["assets"]
        .as_array()
        .and_then(|arr| pick_portable_exe_asset(arr))
        .map(|(u, n)| (Some(u), Some(n)))
        .unwrap_or((None, None));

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
        asset_url,
        asset_name,
        error: None,
    }
}

fn sanitize_exe_filename(raw: Option<&str>) -> String {
    let base = raw
        .and_then(|n| Path::new(n).file_name())
        .and_then(|n| n.to_str())
        .map(|s| s.trim())
        .unwrap_or("");
    if !base.is_empty()
        && base.to_lowercase().ends_with(".exe")
        && !base.chars().any(|c| matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
    {
        base.to_string()
    } else {
        DEFAULT_PORTABLE_EXE_NAME.to_string()
    }
}

fn ps_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;

        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

fn encode_ps_utf16_command(script: &str) -> String {
    let mut bytes = Vec::with_capacity(script.len() * 2);
    for unit in script.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    encode_base64(&bytes)
}

fn strip_unc_prefix(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    if let Some(stripped) = s.strip_prefix(r"\\?\") {
        PathBuf::from(stripped)
    } else {
        p.to_path_buf()
    }
}

fn build_self_update_ps_script(pid: u32, old_exe: &Path, staged_exe: &Path, dest_exe: &Path) -> String {
    let old_q = ps_single_quote(&strip_unc_prefix(old_exe).to_string_lossy());
    let staged_q = ps_single_quote(&strip_unc_prefix(staged_exe).to_string_lossy());
    let dest_q = ps_single_quote(&strip_unc_prefix(dest_exe).to_string_lossy());

    format!(
        r#"$ErrorActionPreference = 'SilentlyContinue'
$pidToWait = {pid}
$oldExe = {old_q}
$staged = {staged_q}
$dest = {dest_q}
try {{ Wait-Process -Id $pidToWait -Timeout 25 }} catch {{}}
for ($i = 0; $i -lt 30; $i++) {{
    if (-not (Test-Path -LiteralPath $oldExe)) {{ break }}
    Remove-Item -LiteralPath $oldExe -Force
    if (-not (Test-Path -LiteralPath $oldExe)) {{ break }}
    Start-Sleep -Milliseconds 200
}}
$placed = $false
for ($i = 0; $i -lt 15; $i++) {{
    try {{
        Move-Item -LiteralPath $staged -Destination $dest -Force -ErrorAction Stop
        $placed = $true
        break
    }} catch {{
        try {{
            Copy-Item -LiteralPath $staged -Destination $dest -Force -ErrorAction Stop
            Remove-Item -LiteralPath $staged -Force
            $placed = $true
            break
        }} catch {{
            Start-Sleep -Milliseconds 250
        }}
    }}
}}
if ($placed -and (Test-Path -LiteralPath $dest)) {{
    Start-Process -FilePath $dest -WorkingDirectory (Split-Path -Parent $dest)
}}"#
    )
}

/// Downloads the new portable EXE into temp, validates its PE signature,
/// and spawns a hidden PowerShell helper that replaces the running EXE after exit.
pub fn download_and_apply_update<F>(
    asset_url: &str,
    asset_name: Option<&str>,
    on_progress: F,
) -> Result<(), String>
where
    F: Fn(u8, &str),
{
    let url = asset_url.trim();
    if !url.starts_with("https://") {
        return Err("URL de atualização inválida.".to_string());
    }

    let current_exe = std::env::current_exe()
        .map_err(|e| format!("Não foi possível localizar o executável atual: {e}"))?;
    let target_dir = current_exe
        .parent()
        .ok_or_else(|| "Diretório do executável inválido.".to_string())?;
    let dest_exe = target_dir.join(sanitize_exe_filename(asset_name));

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let staged_exe = std::env::temp_dir().join(format!("regirako_update_{stamp}.exe"));

    on_progress(0, "downloading");
    let client = build_http_client(300)?;
    let size = match download_file(&client, url, &staged_exe, |pct| {
        on_progress(pct, "downloading");
    }) {
        Ok(s) => s,
        Err(e) => {
            let _ = fs::remove_file(&staged_exe);
            return Err(e);
        }
    };

    if size < 1_048_576 || !is_real_pe_executable(&staged_exe) {
        let _ = fs::remove_file(&staged_exe);
        return Err("O arquivo baixado da atualização não é um executável Windows válido.".to_string());
    }

    on_progress(100, "applying");

    let script = build_self_update_ps_script(
        std::process::id(),
        &current_exe,
        &staged_exe,
        &dest_exe,
    );
    let encoded = encode_ps_utf16_command(&script);

    Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-EncodedCommand",
            &encoded,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| {
            let _ = fs::remove_file(&staged_exe);
            format!("Falha ao iniciar o atualizador: {e}")
        })?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn compares_semver_tags_correctly() {
        let cur = parse_loose_semver("1.0.0").unwrap();
        let next = parse_loose_semver("v1.1.0").unwrap();
        let same = parse_loose_semver("v1.0.0").unwrap();
        assert!(next > cur);
        assert!(!(same > cur));
    }

    #[test]
    fn picks_portable_exe_over_setup_asset() {
        let assets = vec![
            json!({ "name": "Regirako.-.Essential.Pack.Setup.exe", "label": "Regirako - Essential Pack Setup.exe", "browser_download_url": "https://example.com/setup.exe" }),
            json!({ "name": "Regirako.-.Essential.Pack.exe", "label": "Regirako - Essential Pack.exe", "browser_download_url": "https://example.com/portable.exe" }),
        ];
        let picked = pick_portable_exe_asset(&assets).unwrap();
        assert_eq!(picked.0, "https://example.com/portable.exe");
        assert_eq!(picked.1, "Regirako - Essential Pack.exe");

        // Fallback when `label` is absent on GitHub dot-escaped `name`
        let dot_only = vec![
            json!({ "name": "Regirako.-.Essential.Pack.exe", "browser_download_url": "https://example.com/portable.exe" }),
        ];
        let picked2 = pick_portable_exe_asset(&dot_only).unwrap();
        assert_eq!(picked2.1, "Regirako - Essential Pack.exe");
    }

    #[test]
    fn encodes_base64_and_sanitizes_exe_names() {
        assert_eq!(encode_base64(b"hi"), "aGk=");
        assert_eq!(
            sanitize_exe_filename(Some("Regirako - Essential Pack.exe")),
            "Regirako - Essential Pack.exe"
        );
        assert_eq!(
            sanitize_exe_filename(Some("../evil:name.exe")),
            DEFAULT_PORTABLE_EXE_NAME
        );
        assert_eq!(
            sanitize_exe_filename(Some("bad.txt")),
            DEFAULT_PORTABLE_EXE_NAME
        );
    }

    #[test]
    fn builds_self_update_script_safely() {
        let script = build_self_update_ps_script(
            1234,
            Path::new(r"D:\Pasta 'Teste'\Regirako - Essencial Pack.exe"),
            Path::new(r"C:\Temp\regirako_update_1.exe"),
            Path::new(r"D:\Pasta 'Teste'\Regirako - Essential Pack.exe"),
        );
        assert!(script.contains("'D:\\Pasta ''Teste''\\Regirako - Essencial Pack.exe'"));
        assert!(script.contains("Wait-Process -Id $pidToWait"));
    }
}
