use crate::system::{
    decode_console_bytes, format_err_i18n, get_msi_registered_package_name, i18n_msg,
    is_real_pe_executable, open_external, run_command_hidden, unpack_i18n_msg, CREATE_NO_WINDOW,
};
use regex::Regex;
use reqwest::blocking::Client;
use reqwest::header::{ACCEPT, ACCEPT_LANGUAGE, CONTENT_LENGTH, CONTENT_TYPE, ORIGIN, REFERER, USER_AGENT};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashSet};
use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};
use winreg::RegKey;
use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0";

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn estimate_ms(pkg: &str) -> u64 {
    match pkg {
        "directx" => 60_000,
        "vcredist" => 240_000,
        "netframework" => 360_000,
        "xna" => 40_000,
        "openal" => 20_000,
        "java" => 80_000,
        "dotnetsdk" => 480_000,
        "store" => 180_000,
        _ => 60_000,
    }
}

pub fn build_http_client(timeout_secs: u64) -> Result<Client, String> {
    Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .use_native_tls()
        .build()
        .map_err(|e| {
            let err = e.to_string();
            i18n_msg(
                "logHttpClientInitErr",
                json!({ "err": err }),
                &format!("Falha ao inicializar cliente HTTP: {err}"),
            )
        })
}

pub fn download_file<F>(client: &Client, url: &str, dest: &Path, on_progress: F) -> Result<u64, String>
where
    F: Fn(u8),
{
    let mut resp = client
        .get(url)
        .header(USER_AGENT, BROWSER_UA)
        .header(ACCEPT, "application/octet-stream,application/x-msdownload,*/*")
        .send()
        .map_err(|e| {
            let err = e.to_string();
            i18n_msg(
                "logDownloadReqErr",
                json!({ "err": err }),
                &format!("Erro na requisição de download: {err}"),
            )
        })?;

    if !resp.status().is_success() {
        let status = resp.status().to_string();
        return Err(i18n_msg(
            "logDownloadHttpStatus",
            json!({ "status": status }),
            &format!("Download retornou status HTTP {status}"),
        ));
    }

    let total: u64 = resp
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(0);

    if let Some(parent) = dest.parent() {
        let _ = fs::create_dir_all(parent);
    }

    let file = File::create(dest).map_err(|e| {
        let err = e.to_string();
        i18n_msg(
            "logFileCreateErr",
            json!({ "err": err }),
            &format!("Erro ao criar arquivo: {err}"),
        )
    })?;
    let mut writer = BufWriter::new(file);
    let mut buf = [0u8; 64 * 1024];
    let mut received: u64 = 0;
    let mut last_sent: i16 = -1;

    loop {
        let n = resp.read(&mut buf).map_err(|e| {
            let err = e.to_string();
            i18n_msg(
                "logDownloadReadErr",
                json!({ "err": err }),
                &format!("Erro durante download: {err}"),
            )
        })?;
        if n == 0 {
            break;
        }
        writer.write_all(&buf[..n]).map_err(|e| {
            let err = e.to_string();
            i18n_msg(
                "logFileWriteErr",
                json!({ "err": err }),
                &format!("Erro ao gravar arquivo: {err}"),
            )
        })?;
        received += n as u64;
        if total > 0 {
            let pct = (((received as f64) / (total as f64)) * 100.0)
                .round()
                .clamp(0.0, 100.0) as u8;
            if (pct as i16) != last_sent {
                last_sent = pct as i16;
                on_progress(pct);
            }
        }
    }

    writer.flush().map_err(|e| {
        let err = e.to_string();
        i18n_msg(
            "logFileFlushErr",
            json!({ "err": err }),
            &format!("Erro ao finalizar arquivo: {err}"),
        )
    })?;
    Ok(received)
}

struct SpawnResult {
    ok: bool,
    code: i32,
    error: Option<String>,
}

struct ProgressTicker {
    state: Arc<(Mutex<bool>, Condvar)>,
    handle: Option<std::thread::JoinHandle<()>>,
    cb: Option<Arc<dyn Fn(u8) + Send + Sync>>,
}

impl ProgressTicker {
    fn start(est_ms: u64, on_progress: Option<Arc<dyn Fn(u8) + Send + Sync>>) -> Self {
        let state = Arc::new((Mutex::new(false), Condvar::new()));
        let handle = on_progress.as_ref().map(|cb_ref| {
            let state_clone = Arc::clone(&state);
            let cb = Arc::clone(cb_ref);
            std::thread::spawn(move || {
                let start = Instant::now();
                let (lock, cvar) = &*state_clone;
                let mut stopped = lock.lock().unwrap_or_else(|e| e.into_inner());
                while !*stopped {
                    let (guard, _) = cvar
                        .wait_timeout(stopped, Duration::from_secs(1))
                        .unwrap_or_else(|e| e.into_inner());
                    stopped = guard;
                    if *stopped {
                        break;
                    }
                    let elapsed = start.elapsed().as_millis() as f64;
                    let ratio = (elapsed / (est_ms.max(1) as f64)).min(1.0);
                    let pct = (ratio * 95.0).round().min(95.0) as u8;
                    cb(pct);
                }
            })
        });
        Self {
            state,
            handle,
            cb: on_progress,
        }
    }

    fn finish(mut self, success: bool) {
        {
            let (lock, cvar) = &*self.state;
            let mut stopped = lock.lock().unwrap_or_else(|e| e.into_inner());
            *stopped = true;
            cvar.notify_all();
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        if success {
            if let Some(cb) = self.cb {
                cb(100);
            }
        }
    }
}

fn spawn_installer<F>(
    file_path: &Path,
    args: &[&str],
    est_ms: u64,
    on_progress: Option<F>,
    hidden: bool,
) -> SpawnResult
where
    F: Fn(u8) + Send + Sync + 'static,
{
    let cb_arc = on_progress.map(|cb| Arc::new(cb) as Arc<dyn Fn(u8) + Send + Sync>);
    let ticker = ProgressTicker::start(est_ms, cb_arc);

    let mut cmd = Command::new(file_path);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if hidden {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let result = match cmd.spawn() {
        Ok(mut child) => match child.wait() {
            Ok(status) => {
                let code = status.code().unwrap_or(-1);
                SpawnResult {
                    ok: code == 0 || code == 3010,
                    code,
                    error: None,
                }
            }
            Err(e) => SpawnResult {
                ok: false,
                code: -1,
                error: Some(e.to_string()),
            },
        },
        Err(e) => SpawnResult {
            ok: false,
            code: -1,
            error: Some(e.to_string()),
        },
    };

    ticker.finish(result.ok);
    result
}

fn spawn_err_msg(r: SpawnResult) -> String {
    r.error.unwrap_or_else(|| {
        i18n_msg(
            "logInstallerExitCode",
            json!({ "code": r.code }),
            &format!("Instalador retornou código {}", r.code),
        )
    })
}

fn head_check(client: &Client, url: &str) -> (bool, u16, u64) {
    match client.head(url).header(USER_AGENT, BROWSER_UA).send() {
        Ok(resp) => {
            let status = resp.status().as_u16();
            let len = resp
                .headers()
                .get(CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.trim().parse::<u64>().ok())
                .unwrap_or(0);
            (status == 200, status, len)
        }
        Err(_) => (false, 0, 0),
    }
}

fn extract_zip_native(zip_path: &Path, dest_dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;
    let file = File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| {
        let err = e.to_string();
        i18n_msg(
            "logInvalidZip",
            json!({ "err": err }),
            &format!("ZIP inválido: {err}"),
        )
    })?;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel_path) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let out_path = dest_dir.join(rel_path);
        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| e.to_string())?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut outfile = File::create(&out_path).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut outfile).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn find_files_recursive(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return found;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            found.extend(find_files_recursive(&p));
        } else if p.is_file() {
            found.push(p);
        }
    }
    found
}

fn find_first_with_ext(dir: &Path, ext_no_dot: &str) -> Option<PathBuf> {
    find_files_recursive(dir).into_iter().find(|p| {
        p.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case(ext_no_dot))
            .unwrap_or(false)
    })
}

fn http_get_github_json(client: &Client, url: &str) -> Result<Value, String> {
    let resp = client
        .get(url)
        .header(USER_AGENT, "Regirako")
        .send()
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        let status = resp.status().to_string();
        return Err(i18n_msg(
            "logGithubHttpStatus",
            json!({ "status": status }),
            &format!("GitHub API retornou status HTTP {status}"),
        ));
    }
    resp.json().map_err(|e| e.to_string())
}

fn http_get_html(client: &Client, url: &str) -> Result<String, String> {
    let resp = client
        .get(url)
        .header(USER_AGENT, BROWSER_UA)
        .header(ACCEPT, "text/html,application/xhtml+xml")
        .header(ACCEPT_LANGUAGE, "pt-BR,pt;q=0.9,en;q=0.8")
        .send()
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        let status = resp.status().to_string();
        return Err(i18n_msg(
            "logServerHttpStatus",
            json!({ "status": status, "url": url }),
            &format!("Servidor retornou status HTTP {status} para {url}"),
        ));
    }
    resp.text().map_err(|e| e.to_string())
}

fn get_visual_cpp_url(client: &Client) -> Result<String, String> {
    let json = http_get_github_json(
        client,
        "https://api.github.com/repos/abbodi1406/vcredist/releases/latest",
    )?;
    json["assets"]
        .as_array()
        .and_then(|arr| {
            arr.iter()
                .find(|a| a["name"].as_str() == Some("VisualCppRedist_AIO_x86_x64.exe"))
        })
        .and_then(|a| a["browser_download_url"].as_str())
        .map(|s| s.to_string())
        .ok_or_else(|| {
            i18n_msg(
                "logAssetNotFound",
                json!({}),
                "Não foi possível localizar o asset.",
            )
        })
}

fn get_openal_soft_url(client: &Client) -> Result<(String, String), String> {
    let json = http_get_github_json(
        client,
        "https://api.github.com/repos/kcat/openal-soft/releases/latest",
    )?;
    let version = json["tag_name"].as_str().unwrap_or("latest").to_string();
    let assets = json["assets"].as_array().ok_or_else(|| {
        i18n_msg("logEmptyAssetList", json!({}), "Lista de assets vazia.")
    })?;

    let exact_rx = Regex::new(r"(?i)openal-soft-[\d.]+-bin\.zip$").unwrap();
    let bin_rx = Regex::new(r"(?i)bin\.zip$").unwrap();
    let win_rx = Regex::new(r"(?i)win").unwrap();

    let picked = assets
        .iter()
        .find(|a| {
            a["name"]
                .as_str()
                .map(|n| exact_rx.is_match(n))
                .unwrap_or(false)
        })
        .or_else(|| {
            assets.iter().find(|a| {
                a["name"]
                    .as_str()
                    .map(|n| bin_rx.is_match(n) && win_rx.is_match(n))
                    .unwrap_or(false)
            })
        })
        .or_else(|| {
            assets.iter().find(|a| {
                a["name"]
                    .as_str()
                    .map(|n| bin_rx.is_match(n))
                    .unwrap_or(false)
            })
        });

    let url = picked
        .and_then(|a| a["browser_download_url"].as_str())
        .ok_or_else(|| {
            i18n_msg(
                "logOpenalNotFound",
                json!({}),
                "Não foi possível localizar o pacote binário do OpenAL Soft no GitHub.",
            )
        })?;
    Ok((url.to_string(), version))
}

fn get_xna_url(client: &Client, send: &dyn Fn(&str, &str, Option<&str>)) -> Result<String, String> {
    send(
        &i18n_msg(
            "logXnaSearching",
            json!({}),
            "Consultando a página oficial do Microsoft XNA Framework 4.0...",
        ),
        "info",
        None,
    );
    let html = http_get_html(
        client,
        "https://www.microsoft.com/en-us/download/details.aspx?id=20914",
    )?;

    let patterns = [
        Regex::new(r#"(?i)https?://download\.microsoft\.com/[^"'\s]+xnafx40_redist\.msi"#).unwrap(),
        Regex::new(r#"(?i)https?://[^"'\s]+xnafx40_redist\.msi"#).unwrap(),
    ];

    for rx in patterns {
        if let Some(m) = rx.find(&html) {
            let url = m.as_str().to_string();
            send(
                &i18n_msg(
                    "logOfficialLinkFound",
                    json!({ "url": url }),
                    &format!("Link oficial encontrado: {url}"),
                ),
                "info",
                None,
            );
            return Ok(url);
        }
    }

    Err(i18n_msg(
        "logXnaUrlNotFound",
        json!({}),
        "Não foi possível localizar o link direto do XNA Framework 4.0 na página oficial da Microsoft.",
    ))
}

fn parse_dotnet_sdk_versions(html: &str) -> Vec<String> {
    let sdk_rx = Regex::new(r"(?i)sdk-(10\.\d+\.\d+)-windows-x64-installer").unwrap();
    let fallback_rx =
        Regex::new(r"(?i)/download/dotnet/thank-you/sdk-([\d.]+)-windows-x64-installer").unwrap();

    let mut versions_set: BTreeSet<String> = BTreeSet::new();
    for cap in sdk_rx.captures_iter(html) {
        if let Some(m) = cap.get(1) {
            versions_set.insert(m.as_str().to_string());
        }
    }
    if versions_set.is_empty() {
        for cap in fallback_rx.captures_iter(html) {
            if let Some(m) = cap.get(1) {
                versions_set.insert(m.as_str().to_string());
            }
        }
    }

    let mut versions: Vec<String> = versions_set.into_iter().collect();
    versions.sort_by(|a, b| {
        let parse = |s: &str| -> (u32, u32, u32) {
            let mut it = s.split('.').filter_map(|p| p.parse::<u32>().ok());
            (
                it.next().unwrap_or(0),
                it.next().unwrap_or(0),
                it.next().unwrap_or(0),
            )
        };
        parse(b).cmp(&parse(a))
    });
    versions
}

fn get_dotnet_sdk_url(
    client: &Client,
    send: &dyn Fn(&str, &str, Option<&str>),
) -> Result<(String, String), String> {
    send(
        &i18n_msg(
            "logDotnetSearching",
            json!({}),
            "Consultando a página oficial do .NET 10.0...",
        ),
        "info",
        None,
    );
    let html = http_get_html(client, "https://dotnet.microsoft.com/pt-br/download/dotnet/10.0")?;
    let versions = parse_dotnet_sdk_versions(&html);

    if versions.is_empty() {
        return Err(i18n_msg(
            "logDotnetVersionNotFound",
            json!({}),
            "Não foi possível localizar a versão atual do .NET 10.0 SDK na página oficial.",
        ));
    }

    for v in versions {
        let cdn_url =
            format!("https://builds.dotnet.microsoft.com/dotnet/Sdk/{v}/dotnet-sdk-{v}-win-x64.exe");
        send(
            &i18n_msg(
                "logDotnetCheckingCdn",
                json!({ "ver": v }),
                &format!("Verificando CDN oficial para SDK {v}..."),
            ),
            "info",
            None,
        );
        let (ok, status, length) = head_check(client, &cdn_url);
        if ok {
            let mb = format!("{:.2}", (length as f64) / 1024.0 / 1024.0);
            send(
                &i18n_msg(
                    "logDotnetConfirmed",
                    json!({ "ver": v, "mb": mb }),
                    &format!("Versão confirmada: SDK {v} ({mb} MB no servidor)"),
                ),
                "info",
                None,
            );
            return Ok((cdn_url, v));
        }
        send(
            &i18n_msg(
                "logDotnetCdnMissing",
                json!({ "ver": v, "status": status }),
                &format!("SDK {v} não disponível no CDN (status {status}). Tentando versão anterior..."),
            ),
            "error",
            None,
        );
    }

    send(
        &i18n_msg(
            "logDotnetCdnFallbackBrowser",
            json!({}),
            "Não foi possível acessar o CDN oficial. Abrindo a página de download no navegador...",
        ),
        "error",
        None,
    );
    let _ = open_external("https://dotnet.microsoft.com/pt-br/download/dotnet/10.0");
    Err(i18n_msg(
        "logDotnetAllCdnFailed",
        json!({}),
        "Todos os links do CDN oficial falharam. A página de download foi aberta no navegador para download manual.",
    ))
}

fn parse_java_offline_64_url(html: &str) -> Option<String> {
    let anchor_rx = Regex::new(r#"(?is)<a\b([^>]*)>(.*?)</a>"#).unwrap();
    let href_rx = Regex::new(r#"(?is)href\s*=\s*"([^"]+)""#).unwrap();
    let title_rx = Regex::new(r#"(?is)title\s*=\s*"([^"]*)""#).unwrap();
    let off_rx = Regex::new(r"(?i)off-?line|offline").unwrap();

    for cap in anchor_rx.captures_iter(html) {
        let attrs = cap.get(1).map(|m| m.as_str()).unwrap_or("");
        let text = cap.get(2).map(|m| m.as_str()).unwrap_or("");
        let Some(href_cap) = href_rx.captures(attrs) else {
            continue;
        };
        let href = href_cap.get(1).map(|m| m.as_str()).unwrap_or("");
        let title = title_rx
            .captures(attrs)
            .and_then(|c| c.get(1))
            .map(|m| m.as_str())
            .unwrap_or("");

        let hay = format!("{title} {text}").to_lowercase();
        if hay.contains("windows") && off_rx.is_match(&hay) && hay.contains("64") {
            return Some(href.replace("&amp;", "&"));
        }
    }

    let bundle_rx = Regex::new(
        r#"(?i)https?://javadl\.oracle\.com/webapps/download/AutoDL\?BundleId=[^"'\s&]+(?:&[^"'\s]*)?"#,
    )
    .unwrap();
    bundle_rx
        .find(html)
        .map(|m| m.as_str().replace("&amp;", "&"))
}

fn get_java_offline_url(
    client: &Client,
    send: &dyn Fn(&str, &str, Option<&str>),
) -> Result<String, String> {
    send(
        &i18n_msg(
            "logJavaSearching",
            json!({}),
            "Consultando a página oficial do Java...",
        ),
        "info",
        None,
    );
    let html = http_get_html(client, "https://www.java.com/pt-br/download/manual.jsp")?;

    if let Some(url) = parse_java_offline_64_url(&html) {
        send(
            &i18n_msg(
                "logOfficialLinkFound",
                json!({ "url": url }),
                &format!("Link oficial encontrado: {url}"),
            ),
            "info",
            None,
        );
        return Ok(url);
    }

    Err(i18n_msg(
        "logJavaUrlNotFound",
        json!({}),
        "Não foi possível localizar o link direto do Java (Windows Off-line 64 bits) na página oficial.",
    ))
}

fn install_java_exe(
    installer_path: &Path,
    send: &dyn Fn(&str, &str, Option<&str>),
) -> Result<(), String> {
    send(
        &i18n_msg(
            "logJavaTry1",
            json!({}),
            "Tentativa 1: executando instalador com /s (silencioso)...",
        ),
        "info",
        None,
    );
    let r1 = spawn_installer(
        installer_path,
        &["/s"],
        estimate_ms("java"),
        None::<fn(u8)>,
        true,
    );
    if r1.ok {
        return Ok(());
    }

    send(
        &i18n_msg(
            "logJavaTry1Fail",
            json!({ "code": r1.code }),
            &format!(
                "Tentativa 1 falhou (código {}). Tentando extrair o MSI interno...",
                r1.code
            ),
        ),
        "error",
        None,
    );

    let temp_extract = PathBuf::from(format!("{}_extract", installer_path.display()));
    let _ = fs::create_dir_all(&temp_extract);

    send(
        &i18n_msg(
            "logJavaExtractingMsi",
            json!({}),
            "Extraindo MSI interno do instalador do Java...",
        ),
        "info",
        None,
    );
    let _ = spawn_installer(
        installer_path,
        &["/s", "/extract"],
        60_000,
        None::<fn(u8)>,
        true,
    );

    let msi_path = find_first_with_ext(&temp_extract, "msi").or_else(|| {
        installer_path
            .parent()
            .and_then(|p| find_first_with_ext(p, "msi"))
    });

    if let Some(msi) = msi_path {
        let msi_str = msi.to_string_lossy().to_string();
        send(
            &i18n_msg(
                "logJavaMsiFound",
                json!({ "path": msi_str }),
                &format!("MSI localizado: {msi_str}"),
            ),
            "info",
            None,
        );
        send(
            &i18n_msg(
                "logJavaTry2",
                json!({}),
                "Tentativa 2: instalando MSI via msiexec...",
            ),
            "info",
            None,
        );
        let r3 = spawn_installer(
            Path::new("msiexec.exe"),
            &["/i", &msi_str, "/qn", "/norestart"],
            estimate_ms("java"),
            None::<fn(u8)>,
            true,
        );
        if r3.ok {
            return Ok(());
        }
        send(
            &i18n_msg(
                "logJavaAllFailed",
                json!({ "code": r3.code }),
                &format!("Todas as tentativas falharam (código {}).", r3.code),
            ),
            "error",
            None,
        );
        return Err(i18n_msg(
            "logJavaManualErr",
            json!({}),
            "Não foi possível instalar o Java silenciosamente. Tente executar o instalador manualmente.",
        ));
    }

    send(
        &i18n_msg(
            "logJavaInteractive",
            json!({}),
            "Não foi possível extrair o MSI. Tentando instalação interativa...",
        ),
        "error",
        None,
    );
    let r2 = spawn_installer(
        installer_path,
        &[],
        estimate_ms("java"),
        None::<fn(u8)>,
        false,
    );
    if r2.ok {
        return Ok(());
    }
    send(
        &i18n_msg(
            "logJavaAllFailed",
            json!({ "code": r2.code }),
            &format!("Todas as tentativas falharam (código {}).", r2.code),
        ),
        "error",
        None,
    );
    Err(i18n_msg(
        "logJavaManualErr",
        json!({}),
        "Não foi possível instalar o Java silenciosamente. Tente executar o instalador manualmente.",
    ))
}

fn store_app_info(pkg: &str) -> Option<(&'static str, &'static str)> {
    match pkg {
        "xbox" => Some(("9MV0B5HZVK9Z", "Xbox Installer Gaming App")),
        "gamingservices" => Some(("9MWPM2CQNLHN", "Gaming Services")),
        "gamebar" => Some(("9NZKPSTSNW4P", "Game Bar")),
        "gamebarplugin" => Some(("9NBLGGH537C2", "Xbox Game Bar Plugin")),
        "xboxtcui" => Some(("9NKNC0LD5NN6", "Xbox TCUI")),
        "xboxidentity" => Some(("9WZDNCRD1HKW", "Xbox Identity Provider")),
        "xboxdevices" => Some(("9NBLGGH30XJ3", "Xbox Devices")),
        _ => None,
    }
}

fn fetch_store_links(
    client: &Client,
    product_id: &str,
    send: &dyn Fn(&str, &str, Option<&str>),
) -> Result<Vec<(String, String)>, String> {
    send(
        &i18n_msg(
            "logStoreQuerying",
            json!({}),
            "Consultando catálogo oficial da Microsoft Store...",
        ),
        "info",
        None,
    );

    let body = format!("type=ProductId&url={product_id}&ring=Retail&lang=en-US");
    let mut html = String::new();

    if let Ok(resp) = client
        .post("https://store.rg-adguard.net/api/GetFiles")
        .header(USER_AGENT, BROWSER_UA)
        .header(ACCEPT, "*/*")
        .header(ACCEPT_LANGUAGE, "en-US,en;q=0.9,pt-BR;q=0.8,pt;q=0.7")
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .header(ORIGIN, "https://store.rg-adguard.net")
        .header(REFERER, "https://store.rg-adguard.net/")
        .body(body.clone())
        .send()
    {
        if resp.status().is_success() {
            if let Ok(txt) = resp.text() {
                html = txt;
            }
        }
    }

    // Fallback to built-in curl.exe if direct request returned empty/blocked.
    if !html.contains("<a ") {
        let ua_hdr = format!("User-Agent: {BROWSER_UA}");
        let res = run_command_hidden(
            "curl.exe",
            &[
                "-sS",
                "-L",
                "--max-time",
                "35",
                "-X",
                "POST",
                "https://store.rg-adguard.net/api/GetFiles",
                "-H",
                &ua_hdr,
                "-H",
                "Accept: */*",
                "-H",
                "Accept-Language: en-US,en;q=0.9,pt-BR;q=0.8,pt;q=0.7",
                "-H",
                "Content-Type: application/x-www-form-urlencoded",
                "-H",
                "Origin: https://store.rg-adguard.net",
                "-H",
                "Referer: https://store.rg-adguard.net/",
                "--data-raw",
                &body,
            ],
            40_000,
        );
        if res.code != 0 || res.stdout.is_empty() {
            let detail = if res.stderr.trim().is_empty() {
                "sem resposta"
            } else {
                res.stderr.trim()
            };
            return Err(i18n_msg(
                "logStoreCurlFailed",
                json!({ "code": res.code, "detail": detail }),
                &format!("curl falhou (código {}): {detail}", res.code),
            ));
        }
        html = res.stdout;
    }

    let links = parse_store_html_links(&html);

    if links.is_empty() {
        return Err(i18n_msg(
            "logStoreNoPackages",
            json!({}),
            "Nenhum pacote encontrado no catálogo da Store.",
        ));
    }

    send(
        &i18n_msg(
            "logStorePackagesCount",
            json!({ "count": links.len() }),
            &format!("Encontrados {} pacotes disponíveis.", links.len()),
        ),
        "info",
        None,
    );
    Ok(links)
}

fn parse_store_html_links(html: &str) -> Vec<(String, String)> {
    let rx = Regex::new(r#"(?i)<a href="([^"]+)"[^>]*>([^<]+)</a>"#).unwrap();
    let pkg_rx = Regex::new(r"(?i)\.(msixbundle|appxbundle|msix|appx)$").unwrap();
    let mut links = Vec::new();
    for cap in rx.captures_iter(html) {
        let url = cap
            .get(1)
            .map(|m| m.as_str().replace("&amp;", "&"))
            .unwrap_or_default();
        let filename = cap
            .get(2)
            .map(|m| m.as_str().trim())
            .unwrap_or("")
            .to_string();
        if !url.is_empty() && pkg_rx.is_match(&filename) {
            links.push((url, filename));
        }
    }
    links
}

fn store_pkg_version_key(filename: &str) -> (u32, u32, u32, u32, u32) {
    let ver_rx = Regex::new(r"_(\d+)\.(\d+)\.(\d+)\.(\d+)_").unwrap();
    if let Some(cap) = ver_rx.captures(filename) {
        let p = |i: usize| {
            cap.get(i)
                .and_then(|m| m.as_str().parse::<u32>().ok())
                .unwrap_or(0)
        };
        let a = p(1);
        let eff_a = if (2015..=2019).contains(&a) { 0 } else { a };
        (eff_a, a, p(2), p(3), p(4))
    } else {
        (0, 0, 0, 0, 0)
    }
}

fn pick_best_package(
    links: &[(String, String)],
    send: &dyn Fn(&str, &str, Option<&str>),
) -> Result<(String, String), String> {
    let is_msix = |f: &str| f.to_lowercase().ends_with(".msixbundle");
    let is_appx = |f: &str| f.to_lowercase().ends_with(".appxbundle");
    let is_x64_neutral = |f: &str| {
        let l = f.to_lowercase();
        l.contains("x64") || l.contains("neutral")
    };
    let pick_highest = |pool: Vec<&(String, String)>| -> Option<(String, String)> {
        let x64_or_neutral: Vec<&(String, String)> = pool
            .iter()
            .copied()
            .filter(|(_, f)| is_x64_neutral(f))
            .collect();
        let candidates = if !x64_or_neutral.is_empty() {
            x64_or_neutral
        } else {
            pool
        };
        candidates
            .into_iter()
            .max_by_key(|(_, f)| store_pkg_version_key(f))
            .cloned()
    };

    let msix: Vec<&(String, String)> = links.iter().filter(|(_, f)| is_msix(f)).collect();
    let appx: Vec<&(String, String)> = links.iter().filter(|(_, f)| is_appx(f)).collect();

    let chosen = if !msix.is_empty() {
        pick_highest(msix)
    } else if !appx.is_empty() {
        pick_highest(appx)
    } else {
        None
    };

    let Some(c) = chosen else {
        return Err(i18n_msg(
            "logStoreNoBundle",
            json!({}),
            "Nenhum pacote .msixbundle ou .appxbundle encontrado.",
        ));
    };
    send(
        &i18n_msg(
            "logStorePickedMain",
            json!({ "file": c.1 }),
            &format!("Pacote principal selecionado: {}", c.1),
        ),
        "info",
        None,
    );
    Ok(c)
}

fn pick_store_dependencies(links: &[(String, String)], main_name: &str) -> Vec<(String, String)> {
    use std::collections::HashMap;
    let dep_ext_rx = Regex::new(r"(?i)\.(msix|appx)$").unwrap();
    let ver_split_rx = Regex::new(r"_\d+\.\d+\.\d+\.\d+_").unwrap();

    let mut best_by_family: HashMap<String, (String, String)> = HashMap::new();
    for (url, filename) in links {
        if filename.eq_ignore_ascii_case(main_name) || !dep_ext_rx.is_match(filename) {
            continue;
        }
        let lower = filename.to_lowercase();
        if !lower.contains("_x64_") && !lower.contains("_neutral_") {
            continue;
        }
        let family = ver_split_rx
            .split(&lower)
            .next()
            .unwrap_or(&lower)
            .to_string();
        let candidate = (url.clone(), filename.clone());
        match best_by_family.get(&family) {
            Some((_, prev_name))
                if store_pkg_version_key(prev_name) >= store_pkg_version_key(filename) => {}
            _ => {
                best_by_family.insert(family, candidate);
            }
        }
    }
    let mut out: Vec<(String, String)> = best_by_family.into_values().collect();
    out.sort_by(|a, b| a.1.cmp(&b.1));
    out
}

fn clean_ps_output(text: &str) -> String {
    let ansi_rx = Regex::new(r"\x1b\[[0-9;]*m").unwrap();
    let no_repl = text.replace('\u{FFFD}', "");
    let no_ansi = ansi_rx.replace_all(&no_repl, "");
    no_ansi.replace('\r', "")
}

fn classify_appx_error(raw: &str) -> (&'static str, &'static str) {
    let l = raw.to_lowercase();
    if l.contains("0x80073d06")
        || l.contains("higher version")
        || l.contains("versão superior")
        || l.contains("versao superior")
        || l.contains("versión superior")
        || l.contains("более новая версия")
    {
        return (
            "already-newer",
            "Uma versão atual ou mais recente já está instalada no seu PC. Nada a fazer.",
        );
    }
    if l.contains("0x80073cf3")
        || l.contains("dependencies")
        || l.contains("dependências")
        || l.contains("dependencias")
        || l.contains("зависимост")
    {
        return (
            "missing-deps",
            "Não foi possível instalar: dependências ausentes no sistema.",
        );
    }
    if l.contains("0x80073cf9") || l.contains("cannot install") || l.contains("não foi possível instalar")
    {
        return (
            "install-failed",
            "O Windows recusou a instalação deste pacote.",
        );
    }
    if l.contains("0x80073d02")
        || l.contains("being used")
        || l.contains("em uso")
        || l.contains("в использовании")
    {
        return (
            "in-use",
            "O pacote está em uso por outro processo. Feche jogos e tente novamente.",
        );
    }
    if l.contains("0x800b0109")
        || l.contains("certificate")
        || l.contains("assinatura")
        || l.contains("сертификат")
    {
        return (
            "bad-signature",
            "Assinatura digital inválida no pacote baixado.",
        );
    }
    ("unknown", "O Windows não conseguiu instalar este pacote.")
}

fn appx_error_i18n_key(kind: &str) -> &'static str {
    match kind {
        "already-newer" => "logStoreAlreadyNewer",
        "missing-deps" => "logStoreMissingDeps",
        "install-failed" => "logStoreInstallFailed",
        "in-use" => "logStoreInUse",
        "bad-signature" => "logStoreBadSig",
        _ => "logStoreUnknownErr",
    }
}

fn install_appx_package<F>(
    file_path: &Path,
    dep_paths: &[PathBuf],
    est_ms: u64,
    on_progress: F,
) -> Result<(), String>
where
    F: Fn(u8) + Send + Sync + 'static,
{
    let cb_arc: Arc<dyn Fn(u8) + Send + Sync> = Arc::new(on_progress);
    let ticker = ProgressTicker::start(est_ms, Some(cb_arc));

    let escaped = file_path.to_string_lossy().replace('\'', "''");
    let dep_clause = if dep_paths.is_empty() {
        String::new()
    } else {
        let list = dep_paths
            .iter()
            .map(|p| format!("'{}'", p.to_string_lossy().replace('\'', "''")))
            .collect::<Vec<_>>()
            .join(", ");
        format!(" -DependencyPath @({list})")
    };
    let ps_cmd = format!(
        "[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; $OutputEncoding=[System.Text.Encoding]::UTF8; Add-AppxPackage -Path '{escaped}'{dep_clause} -ForceApplicationShutdown -ErrorAction Stop"
    );
    let res = run_command_hidden(
        "powershell.exe",
        &["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps_cmd],
        600_000,
    );

    ticker.finish(res.code == 0);

    if res.code == 0 {
        Ok(())
    } else {
        let err = if !res.stderr.trim().is_empty() {
            res.stderr
        } else {
            res.stdout
        };
        Err(decode_console_bytes(err.as_bytes()))
    }
}

fn is_real_msi_package(path: &Path) -> bool {
    let Ok(mut f) = File::open(path) else {
        return false;
    };
    let mut magic = [0u8; 8];
    if f.read_exact(&mut magic).is_err() {
        return false;
    }
    magic == [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]
}

fn decode_msi_log(bytes: &[u8]) -> String {
    let utf16_slice = if bytes.starts_with(&[0xFF, 0xFE]) && bytes.len() >= 2 {
        Some(&bytes[2..])
    } else if bytes.len() >= 4 && bytes[1] == 0 && bytes[3] == 0 {
        Some(bytes)
    } else {
        None
    };
    if let Some(raw) = utf16_slice {
        let (chunks, _) = raw.as_chunks::<2>();
        let u16s: Vec<u16> = chunks.iter().map(|c| u16::from_le_bytes(*c)).collect();
        String::from_utf16_lossy(&u16s)
    } else {
        decode_console_bytes(bytes)
    }
}

fn extract_msi_log_error(log_path: &Path) -> Option<String> {
    let bytes = fs::read(log_path).ok()?;
    let text = decode_msi_log(&bytes);
    let err_rx = Regex::new(r"(?i)(error|erro)\s+\d{4}\.").unwrap();
    text.lines()
        .map(str::trim)
        .find(|line| err_rx.is_match(line) || line.contains("1316"))
        .map(|s| s.chars().take(240).collect())
}

fn cleanup_temp_artifacts(temp_base: &Path) {
    for ext in ["exe", "msi", "zip"] {
        let _ = fs::remove_file(temp_base.with_extension(ext));
    }
    let _ = fs::remove_dir_all(temp_base);
    let _ = fs::remove_dir_all(format!("{}_extract", temp_base.display()));
    let _ = fs::remove_dir_all(format!(
        "{}_extract",
        temp_base.with_extension("exe").display()
    ));
}

pub fn install_package<F, P>(pkg: &str, send: F, send_pct: P) -> Value
where
    F: Fn(&str, &str, Option<&str>) + Send + Sync,
    P: Fn(u8) + Send + Sync + Clone + 'static,
{
    let client = match build_http_client(180) {
        Ok(c) => c,
        Err(e) => {
            let (_, _, plain) = unpack_i18n_msg(&e);
            send(&format_err_i18n(&e), "error", None);
            return json!({ "ok": false, "error": plain });
        }
    };

    let temp_base = std::env::temp_dir().join(format!("regirako_{pkg}_{}", now_millis()));

    let outcome: Result<(), String> = (|| {
        match pkg {
            "directx" => {
                let pid = format!("directx-{}", now_millis());
                send(
                    &i18n_msg(
                        "logDirectxStart",
                        json!({}),
                        "Iniciando download do DirectX End-User Runtime...",
                    ),
                    "info",
                    None,
                );
                let url = "https://download.microsoft.com/download/1/7/1/1718CCC4-6315-4D8E-9543-8E28A4E18C4C/dxwebsetup.exe";
                let file = temp_base.with_extension("exe");
                download_file(&client, url, &file, |p| {
                    send(
                        &i18n_msg(
                            "logDownloadingPkg",
                            json!({ "name": "DirectX", "pct": p }),
                            &format!("Baixando DirectX... {p}%"),
                        ),
                        "progress",
                        Some(&pid),
                    );
                })?;
                let done_id = format!("{pid}-done");
                send(
                    &i18n_msg(
                        "logDownloadDoneExec",
                        json!({}),
                        "Download concluído. Executando instalador...",
                    ),
                    "info",
                    Some(&done_id),
                );
                let r = spawn_installer(
                    &file,
                    &["/Q"],
                    estimate_ms("directx"),
                    Some(send_pct.clone()),
                    true,
                );
                if !r.ok {
                    return Err(spawn_err_msg(r));
                }
                send(
                    &i18n_msg(
                        "logDirectxSuccess",
                        json!({}),
                        "DirectX instalado com sucesso.",
                    ),
                    "success",
                    None,
                );
                Ok(())
            }
            "vcredist" => {
                let pid = format!("vcredist-{}", now_millis());
                send(
                    &i18n_msg(
                        "logVcredistStart",
                        json!({}),
                        "Buscando última versão do VisualCppRedist AIO...",
                    ),
                    "info",
                    None,
                );
                let url = get_visual_cpp_url(&client)?;
                let file = temp_base.with_extension("exe");
                download_file(&client, &url, &file, |p| {
                    send(
                        &i18n_msg(
                            "logDownloadingPkg",
                            json!({ "name": "Visual C++ AIO", "pct": p }),
                            &format!("Baixando Visual C++ AIO... {p}%"),
                        ),
                        "progress",
                        Some(&pid),
                    );
                })?;
                let done_id = format!("{pid}-done");
                send(
                    &i18n_msg(
                        "logDownloadDoneExec",
                        json!({}),
                        "Download concluído. Executando instalador...",
                    ),
                    "info",
                    Some(&done_id),
                );
                let r = spawn_installer(
                    &file,
                    &["/ai", "/gm2"],
                    estimate_ms("vcredist"),
                    Some(send_pct.clone()),
                    true,
                );
                if !r.ok {
                    return Err(spawn_err_msg(r));
                }
                send(
                    &i18n_msg(
                        "logVcredistSuccess",
                        json!({}),
                        "Visual C++ AIO instalado com sucesso.",
                    ),
                    "success",
                    None,
                );
                Ok(())
            }
            "netframework" => {
                let pid = format!("netframework-{}", now_millis());
                send(
                    &i18n_msg(
                        "logNetfxStart",
                        json!({}),
                        "Iniciando download do .NET Framework 4.8.1 Runtime...",
                    ),
                    "info",
                    None,
                );
                let url = "https://go.microsoft.com/fwlink/?linkid=2203304";
                let file = temp_base.with_extension("exe");
                download_file(&client, url, &file, |p| {
                    send(
                        &i18n_msg(
                            "logDownloadingPkg",
                            json!({ "name": ".NET Framework 4.8.1", "pct": p }),
                            &format!("Baixando .NET Framework 4.8.1... {p}%"),
                        ),
                        "progress",
                        Some(&pid),
                    );
                })?;
                let done_id = format!("{pid}-done");
                send(
                    &i18n_msg(
                        "logDownloadDoneExec",
                        json!({}),
                        "Download concluído. Executando instalador...",
                    ),
                    "info",
                    Some(&done_id),
                );
                let r = spawn_installer(
                    &file,
                    &["/q", "/norestart"],
                    estimate_ms("netframework"),
                    Some(send_pct.clone()),
                    true,
                );
                if !r.ok {
                    return Err(spawn_err_msg(r));
                }
                send(
                    &i18n_msg(
                        "logNetfxSuccess",
                        json!({}),
                        ".NET Framework 4.8.1 instalado com sucesso.",
                    ),
                    "success",
                    None,
                );
                Ok(())
            }
            "xna" => {
                const XNA_COMPRESSED_GUID: &str = "0AA7CFB2C445A3E47869763FEB56B59E";
                const XNA_PRODUCT_GUID: &str = "{2BFC7AA0-544C-4E3A-8796-67F3BE655BE9}";

                let pid = format!("xna-{}", now_millis());
                let url = get_xna_url(&client, &send)?;
                send(
                    &i18n_msg(
                        "logDownloadUrl",
                        json!({ "url": url }),
                        &format!("Download: {url}"),
                    ),
                    "info",
                    None,
                );
                fs::create_dir_all(&temp_base).map_err(|e| e.to_string())?;
                let canonical_file = temp_base.join("xnafx40_redist.msi");
                let size = download_file(&client, &url, &canonical_file, |p| {
                    send(
                        &i18n_msg(
                            "logDownloadingPkg",
                            json!({ "name": "XNA Framework 4.0", "pct": p }),
                            &format!("Baixando XNA Framework 4.0... {p}%"),
                        ),
                        "progress",
                        Some(&pid),
                    );
                })?;
                let saved_str = canonical_file.display().to_string();
                send(
                    &i18n_msg(
                        "logFileSaved",
                        json!({ "path": saved_str }),
                        &format!("Arquivo salvo: {saved_str}"),
                    ),
                    "info",
                    None,
                );
                let mb = format!("{:.2}", (size as f64) / 1024.0 / 1024.0);
                send(
                    &i18n_msg(
                        "logFileSizeMb",
                        json!({ "mb": mb }),
                        &format!("Tamanho baixado: {mb} MB"),
                    ),
                    "info",
                    None,
                );
                if !canonical_file.exists() {
                    return Err(i18n_msg(
                        "logDownloadedNotFound",
                        json!({}),
                        "O arquivo baixado não foi encontrado.",
                    ));
                }
                if size < 100_000 || !is_real_msi_package(&canonical_file) {
                    send(
                        &i18n_msg(
                            "logXnaInvalidWarn",
                            json!({ "size": size }),
                            &format!(
                                "Aviso: o arquivo baixado ({size} bytes) não é um pacote MSI válido."
                            ),
                        ),
                        "error",
                        None,
                    );
                    return Err(i18n_msg(
                        "logXnaInvalidErr",
                        json!({}),
                        "Download inválido do XNA Framework. Tente novamente.",
                    ));
                }
                let done_id = format!("{pid}-done");
                send(
                    &i18n_msg(
                        "logDownloadDoneExec",
                        json!({}),
                        "Download concluído. Executando instalador...",
                    ),
                    "info",
                    Some(&done_id),
                );

                // Preserve canonical `xnafx40_redist.msi` on fresh systems; if an older install
                // registered a different PackageName in Windows Installer, match it first to avoid Error 1316.
                let registered_name = get_msi_registered_package_name(XNA_COMPRESSED_GUID);
                let run_file = match registered_name.as_deref() {
                    Some(name) if !name.eq_ignore_ascii_case("xnafx40_redist.msi") => {
                        let matched = temp_base.join(name);
                        if fs::copy(&canonical_file, &matched).is_ok() {
                            matched
                        } else {
                            canonical_file.clone()
                        }
                    }
                    _ => canonical_file.clone(),
                };
                let log_path = temp_base.join("xna_install.log");
                let log_str = log_path.to_string_lossy().to_string();
                let run_str = run_file.to_string_lossy().to_string();

                let mut r = spawn_installer(
                    Path::new("msiexec.exe"),
                    &["/i", &run_str, "/qn", "/norestart", "/l*v", &log_str],
                    estimate_ms("xna"),
                    Some(send_pct.clone()),
                    true,
                );

                if !r.ok
                    && r.code == 1603
                    && (registered_name.is_some()
                        || extract_msi_log_error(&log_path)
                            .map(|l| l.contains("1316"))
                            .unwrap_or(false))
                {
                    send(
                        &i18n_msg(
                            "logXnaRepairing",
                            json!({}),
                            "Instalação anterior do XNA detectada; reparando registro do pacote...",
                        ),
                        "info",
                        None,
                    );
                    let _ = spawn_installer(
                        Path::new("msiexec.exe"),
                        &["/x", XNA_PRODUCT_GUID, "/qn", "/norestart"],
                        30_000,
                        None::<fn(u8)>,
                        true,
                    );
                    let canon_str = canonical_file.to_string_lossy().to_string();
                    r = spawn_installer(
                        Path::new("msiexec.exe"),
                        &["/i", &canon_str, "/qn", "/norestart", "/l*v", &log_str],
                        estimate_ms("xna"),
                        Some(send_pct.clone()),
                        true,
                    );
                }

                if !r.ok {
                    if let Some(detail) = extract_msi_log_error(&log_path) {
                        send(
                            &i18n_msg(
                                "logXnaMsiDetail",
                                json!({ "detail": detail }),
                                &format!("Detalhe MSI: {detail}"),
                            ),
                            "error",
                            None,
                        );
                    }
                    return Err(spawn_err_msg(r));
                }
                send(
                    &i18n_msg(
                        "logXnaSuccess",
                        json!({}),
                        "Microsoft XNA Framework 4.0 instalado com sucesso.",
                    ),
                    "success",
                    None,
                );
                Ok(())
            }
            "openal" => {
                let pid = format!("openal-{}", now_millis());
                send(
                    &i18n_msg(
                        "logOpenalStart",
                        json!({}),
                        "Buscando a versão mais recente do OpenAL Soft no GitHub...",
                    ),
                    "info",
                    None,
                );
                let (url, version) = get_openal_soft_url(&client)?;
                send(
                    &i18n_msg(
                        "logVersionFound",
                        json!({ "ver": version }),
                        &format!("Versão encontrada: {version}"),
                    ),
                    "info",
                    None,
                );
                send(
                    &i18n_msg(
                        "logDownloadUrl",
                        json!({ "url": url }),
                        &format!("Download: {url}"),
                    ),
                    "info",
                    None,
                );

                let file = temp_base.with_extension("zip");
                let size = download_file(&client, &url, &file, |p| {
                    send(
                        &i18n_msg(
                            "logDownloadingPkg",
                            json!({ "name": "OpenAL Soft", "pct": p }),
                            &format!("Baixando OpenAL Soft... {p}%"),
                        ),
                        "progress",
                        Some(&pid),
                    );
                })?;
                let saved_str = file.display().to_string();
                send(
                    &i18n_msg(
                        "logFileSaved",
                        json!({ "path": saved_str }),
                        &format!("Arquivo salvo: {saved_str}"),
                    ),
                    "info",
                    None,
                );
                let kb = format!("{:.2}", (size as f64) / 1024.0);
                send(
                    &i18n_msg(
                        "logFileSizeKb",
                        json!({ "kb": kb }),
                        &format!("Tamanho baixado: {kb} KB"),
                    ),
                    "info",
                    None,
                );
                if !file.exists() {
                    return Err(i18n_msg(
                        "logDownloadedNotFound",
                        json!({}),
                        "O arquivo baixado não foi encontrado.",
                    ));
                }
                if size < 50_000 {
                    send(
                        &i18n_msg(
                            "logSmallHtmlWarn",
                            json!({ "size": size }),
                            &format!(
                                "Aviso: o arquivo baixado é muito pequeno ({size} bytes). Provavelmente é uma página HTML."
                            ),
                        ),
                        "error",
                        None,
                    );
                    return Err(i18n_msg(
                        "logOpenalInvalidErr",
                        json!({}),
                        "Download do OpenAL Soft inválido. Tente novamente.",
                    ));
                }

                let done_id = format!("{pid}-done");
                send(
                    &i18n_msg(
                        "logDownloadDoneExtract",
                        json!({}),
                        "Download concluído. Extraindo arquivo...",
                    ),
                    "info",
                    Some(&done_id),
                );
                let extract_dir = PathBuf::from(format!("{}_extract", temp_base.display()));
                send(
                    &i18n_msg(
                        "logOpenalExtracting",
                        json!({}),
                        "Extraindo pacote OpenAL Soft em Rust...",
                    ),
                    "info",
                    None,
                );
                extract_zip_native(&file, &extract_dir)?;
                send(
                    &i18n_msg(
                        "logExtractSuccess",
                        json!({}),
                        "Extração concluída com sucesso.",
                    ),
                    "info",
                    None,
                );

                let all_files = find_files_recursive(&extract_dir);
                let find_dll = |name: &str, arch_hint: Option<&str>| -> Option<PathBuf> {
                    if let Some(hint) = arch_hint {
                        let hint_lower = hint.to_lowercase();
                        if let Some(exact) = all_files.iter().find(|p| {
                            p.file_name()
                                .and_then(|n| n.to_str())
                                .map(|n| n.eq_ignore_ascii_case(name))
                                .unwrap_or(false)
                                && p.to_string_lossy().to_lowercase().contains(&hint_lower)
                        }) {
                            return Some(exact.clone());
                        }
                    }
                    all_files
                        .iter()
                        .find(|p| {
                            p.file_name()
                                .and_then(|n| n.to_str())
                                .map(|n| n.eq_ignore_ascii_case(name))
                                .unwrap_or(false)
                        })
                        .cloned()
                };

                let sys_root =
                    std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
                let system32 = PathBuf::from(&sys_root).join("System32");
                let syswow64 = PathBuf::from(&sys_root).join("SysWOW64");

                let dll_x64 = find_dll("OpenAL32.dll", Some("win64")).ok_or_else(|| {
                    i18n_msg(
                        "logOpenalMissingDll",
                        json!({}),
                        "A DLL OpenAL32.dll não foi encontrada dentro do pacote OpenAL Soft.",
                    )
                })?;
                let dll_path = dll_x64.display().to_string();
                send(
                    &i18n_msg(
                        "logOpenalFoundDll",
                        json!({ "path": dll_path }),
                        &format!("OpenAL32.dll localizada: {dll_path}"),
                    ),
                    "info",
                    None,
                );

                if !is_real_pe_executable(&dll_x64) {
                    return Err(i18n_msg(
                        "logOpenalInvalidPe",
                        json!({}),
                        "A DLL OpenAL32.dll extraída não é um arquivo PE válido.",
                    ));
                }

                let sys32_str = system32.display().to_string();
                send(
                    &i18n_msg(
                        "logOpenalCopyingSystem32",
                        json!({ "dir": sys32_str }),
                        &format!("Copiando OpenAL32.dll (x64) para {sys32_str}..."),
                    ),
                    "info",
                    None,
                );
                fs::copy(&dll_x64, system32.join("OpenAL32.dll")).map_err(|e| {
                    let err = e.to_string();
                    i18n_msg(
                        "logOpenalCopySystem32Err",
                        json!({ "err": err }),
                        &format!("Falha ao copiar OpenAL32.dll: {err}. Verifique se o Regirako está sendo executado como Administrador."),
                    )
                })?;
                send(
                    &i18n_msg(
                        "logOpenalInstalledSystem32",
                        json!({ "file": "OpenAL32.dll" }),
                        "OpenAL32.dll instalada em System32.",
                    ),
                    "info",
                    None,
                );

                for extra_name in ["wrap_oal.dll", "soft_oal.dll"] {
                    if let Some(src) = find_dll(extra_name, Some("win64")) {
                        if is_real_pe_executable(&src) {
                            match fs::copy(&src, system32.join(extra_name)) {
                                Ok(_) => send(
                                    &i18n_msg(
                                        "logOpenalInstalledSystem32",
                                        json!({ "file": extra_name }),
                                        &format!("{extra_name} instalada em System32."),
                                    ),
                                    "info",
                                    None,
                                ),
                                Err(e) => {
                                    let err = e.to_string();
                                    send(
                                        &i18n_msg(
                                            "logOpenalCopyWarn",
                                            json!({ "file": extra_name, "err": err }),
                                            &format!("Aviso: não foi possível copiar {extra_name}: {err}"),
                                        ),
                                        "error",
                                        None,
                                    );
                                }
                            }
                        }
                    }
                }

                // Also install 32-bit OpenAL DLLs to SysWOW64 for older 32-bit games.
                if syswow64.exists() {
                    for dll32_name in ["OpenAL32.dll", "soft_oal.dll", "wrap_oal.dll"] {
                        if let Some(src32) = find_dll(dll32_name, Some("win32")) {
                            if is_real_pe_executable(&src32)
                                && fs::copy(&src32, syswow64.join(dll32_name)).is_ok()
                            {
                                send(
                                    &i18n_msg(
                                        "logOpenalInstalledSyswow64",
                                        json!({ "file": dll32_name }),
                                        &format!("{dll32_name} (x86) instalada em SysWOW64."),
                                    ),
                                    "info",
                                    None,
                                );
                            }
                        }
                    }
                }

                if let Ok((key, _)) =
                    RegKey::predef(HKEY_LOCAL_MACHINE).create_subkey(r"SOFTWARE\Regirako\EssentialPack")
                {
                    let clean_ver = version.trim_start_matches(['v', 'V']);
                    if !clean_ver.is_empty() && !clean_ver.eq_ignore_ascii_case("latest") {
                        let _ = key.set_value("OpenALVersion", &clean_ver);
                    }
                }

                send(
                    &i18n_msg(
                        "logOpenalSuccess",
                        json!({}),
                        "OpenAL Soft instalado com sucesso.",
                    ),
                    "success",
                    None,
                );
                Ok(())
            }
            "java" => {
                let pid = format!("java-{}", now_millis());
                let url = get_java_offline_url(&client, &send)?;
                send(
                    &i18n_msg(
                        "logDownloadUrl",
                        json!({ "url": url }),
                        &format!("Download: {url}"),
                    ),
                    "info",
                    None,
                );
                let file = temp_base.with_extension("exe");
                let size = download_file(&client, &url, &file, |p| {
                    send(
                        &i18n_msg(
                            "logDownloadingPkg",
                            json!({ "name": "Java (x64)", "pct": p }),
                            &format!("Baixando Java (Windows Off-line 64 bits)... {p}%"),
                        ),
                        "progress",
                        Some(&pid),
                    );
                })?;
                let saved_str = file.display().to_string();
                send(
                    &i18n_msg(
                        "logFileSaved",
                        json!({ "path": saved_str }),
                        &format!("Arquivo salvo: {saved_str}"),
                    ),
                    "info",
                    None,
                );
                let mb = format!("{:.2}", (size as f64) / 1024.0 / 1024.0);
                send(
                    &i18n_msg(
                        "logFileSizeMb",
                        json!({ "mb": mb }),
                        &format!("Tamanho baixado: {mb} MB"),
                    ),
                    "info",
                    None,
                );
                if !file.exists() {
                    return Err(i18n_msg(
                        "logDownloadedNotFound",
                        json!({}),
                        "O arquivo baixado não foi encontrado.",
                    ));
                }
                if size < 1024 * 1024 {
                    send(
                        &i18n_msg(
                            "logSmallHtmlWarn",
                            json!({ "size": size }),
                            &format!(
                                "Aviso: o arquivo baixado é muito pequeno ({size} bytes). Provavelmente é uma página HTML."
                            ),
                        ),
                        "error",
                        None,
                    );
                    return Err(i18n_msg(
                        "logJavaInvalidErr",
                        json!({}),
                        "Download inválido do Java. Tente novamente.",
                    ));
                }
                if !is_real_pe_executable(&file) {
                    return Err(i18n_msg(
                        "logInvalidExeErr",
                        json!({}),
                        "O conteúdo baixado não é um .exe válido.",
                    ));
                }
                let done_id = format!("{pid}-done");
                send(
                    &i18n_msg(
                        "logExeValidatedSilent",
                        json!({}),
                        "Arquivo validado como executável Windows. Iniciando instalação silenciosa...",
                    ),
                    "info",
                    Some(&done_id),
                );
                install_java_exe(&file, &send)?;
                send(
                    &i18n_msg(
                        "logJavaSuccess",
                        json!({}),
                        "Java instalado com sucesso.",
                    ),
                    "success",
                    None,
                );
                Ok(())
            }
            "dotnetsdk" => {
                let pid = format!("dotnetsdk-{}", now_millis());
                send(
                    &i18n_msg(
                        "logDotnetStart",
                        json!({}),
                        "Buscando versão mais recente do .NET 10.0 SDK...",
                    ),
                    "info",
                    None,
                );
                let (url, ver) = get_dotnet_sdk_url(&client, &send)?;
                send(
                    &i18n_msg(
                        "logDownloadUrl",
                        json!({ "url": url }),
                        &format!("Download: {url}"),
                    ),
                    "info",
                    None,
                );
                let file = temp_base.with_extension("exe");
                let size = download_file(&client, &url, &file, |p| {
                    send(
                        &i18n_msg(
                            "logDownloadingPkg",
                            json!({ "name": ".NET 10.0 SDK", "pct": p }),
                            &format!("Baixando .NET 10.0 SDK... {p}%"),
                        ),
                        "progress",
                        Some(&pid),
                    );
                })?;
                let saved_str = file.display().to_string();
                send(
                    &i18n_msg(
                        "logFileSaved",
                        json!({ "path": saved_str }),
                        &format!("Arquivo salvo: {saved_str}"),
                    ),
                    "info",
                    None,
                );
                let mb = format!("{:.2}", (size as f64) / 1024.0 / 1024.0);
                send(
                    &i18n_msg(
                        "logFileSizeMb",
                        json!({ "mb": mb }),
                        &format!("Tamanho baixado: {mb} MB"),
                    ),
                    "info",
                    None,
                );
                if !file.exists() {
                    return Err(i18n_msg(
                        "logDownloadedNotFound",
                        json!({}),
                        "O arquivo baixado não foi encontrado.",
                    ));
                }
                if size < 1024 * 1024 {
                    send(
                        &i18n_msg(
                            "logSmallHtmlWarn",
                            json!({ "size": size }),
                            &format!(
                                "Aviso: o arquivo baixado é muito pequeno ({size} bytes). Provavelmente é uma página HTML, não um instalador."
                            ),
                        ),
                        "error",
                        None,
                    );
                    return Err(i18n_msg(
                        "logDotnetHtmlErr",
                        json!({}),
                        "Download inválido: a Microsoft devolveu uma página em vez do instalador. Tente novamente ou abra a página no navegador.",
                    ));
                }
                if !is_real_pe_executable(&file) {
                    return Err(i18n_msg(
                        "logInvalidExeOpenBrowserErr",
                        json!({}),
                        "O conteúdo baixado não é um .exe. Abra a URL no navegador para baixar manualmente.",
                    ));
                }
                let done_id = format!("{pid}-done");
                send(
                    &i18n_msg(
                        "logExeValidatedInstalling",
                        json!({}),
                        "Arquivo validado como executável Windows. Instalando...",
                    ),
                    "info",
                    Some(&done_id),
                );
                let r = spawn_installer(
                    &file,
                    &["/install", "/quiet", "/norestart"],
                    estimate_ms("dotnetsdk"),
                    Some(send_pct.clone()),
                    true,
                );
                if !r.ok {
                    let detail = r.error.unwrap_or_else(|| format!("código {}", r.code));
                    send(
                        &i18n_msg(
                            "logInstallerExecFailed",
                            json!({ "detail": detail }),
                            &format!("Falha ao executar instalador: {detail}"),
                        ),
                        "error",
                        None,
                    );
                    return Err(i18n_msg(
                        "logDotnetTempExecErr",
                        json!({}),
                        "O instalador do .NET não pôde ser executado. Verifique se o Windows permite executar arquivos baixados em %TEMP%.",
                    ));
                }
                send(
                    &i18n_msg(
                        "logDotnetSuccess",
                        json!({ "ver": ver }),
                        &format!(".NET 10.0 SDK {ver} instalado com sucesso."),
                    ),
                    "success",
                    None,
                );
                Ok(())
            }
            _ => {
                if let Some((product_id, app_name)) = store_app_info(pkg) {
                    send(
                        &i18n_msg(
                            "logStorePreparing",
                            json!({ "app": app_name }),
                            &format!("Preparando Microsoft Store: {app_name}..."),
                        ),
                        "info",
                        None,
                    );
                    let links = fetch_store_links(&client, product_id, &send)?;
                    let (main_url, main_name) = pick_best_package(&links, &send)?;
                    fs::create_dir_all(&temp_base).map_err(|e| e.to_string())?;
                    let main_path = temp_base.join(&main_name);

                    let pid = format!("store-{product_id}-{}", now_millis());
                    send(
                        &i18n_msg(
                            "logDownloadingPkg",
                            json!({ "name": main_name, "pct": 0 }),
                            &format!("Baixando {main_name}... 0%"),
                        ),
                        "progress",
                        Some(&pid),
                    );
                    download_file(&client, &main_url, &main_path, |p| {
                        send(
                            &i18n_msg(
                                "logDownloadingPkg",
                                json!({ "name": main_name, "pct": p }),
                                &format!("Baixando {main_name}... {p}%"),
                            ),
                            "progress",
                            Some(&pid),
                        );
                    })?;

                    send(
                        &i18n_msg(
                            "logStoreDownloadDoneInstalling",
                            json!({}),
                            "Download concluído. Instalando pacote...",
                        ),
                        "info",
                        None,
                    );
                    let first_try =
                        install_appx_package(&main_path, &[], estimate_ms("store"), send_pct.clone());
                    let final_res = match first_try {
                        Ok(()) => Ok(()),
                        Err(ref raw_err) if classify_appx_error(raw_err).0 == "missing-deps" => {
                            let deps = pick_store_dependencies(&links, &main_name);
                            if deps.is_empty() {
                                first_try
                            } else {
                                send(
                                    &i18n_msg(
                                        "logStoreMissingDepsDownloading",
                                        json!({ "count": deps.len() }),
                                        &format!(
                                            "Dependências ausentes detectadas. Baixando {} pacote(s) de suporte...",
                                            deps.len()
                                        ),
                                    ),
                                    "info",
                                    None,
                                );
                                let deps_dir = temp_base.join("deps");
                                let _ = fs::create_dir_all(&deps_dir);
                                let mut dep_paths = Vec::with_capacity(deps.len());
                                for (dep_url, dep_name) in deps {
                                    let dpath = deps_dir.join(&dep_name);
                                    let dpid = format!("store-dep-{}-{}", product_id, now_millis());
                                    send(
                                        &i18n_msg(
                                            "logDownloadingPkg",
                                            json!({ "name": dep_name, "pct": 0 }),
                                            &format!("Baixando {dep_name}... 0%"),
                                        ),
                                        "progress",
                                        Some(&dpid),
                                    );
                                    download_file(&client, &dep_url, &dpath, |p| {
                                        send(
                                            &i18n_msg(
                                                "logDownloadingPkg",
                                                json!({ "name": dep_name, "pct": p }),
                                                &format!("Baixando {dep_name}... {p}%"),
                                            ),
                                            "progress",
                                            Some(&dpid),
                                        );
                                    })?;
                                    dep_paths.push(dpath);
                                }
                                send(
                                    &i18n_msg(
                                        "logStoreReinstallingWithDeps",
                                        json!({}),
                                        "Reinstalando pacote principal com dependências...",
                                    ),
                                    "info",
                                    None,
                                );
                                install_appx_package(
                                    &main_path,
                                    &dep_paths,
                                    estimate_ms("store"),
                                    send_pct.clone(),
                                )
                            }
                        }
                        Err(_) => first_try,
                    };

                    match final_res {
                        Ok(()) => {
                            send(
                                &i18n_msg(
                                    "logStoreInstalledSuccess",
                                    json!({ "app": app_name }),
                                    &format!("{app_name} instalado com sucesso."),
                                ),
                                "success",
                                None,
                            );
                            Ok(())
                        }
                        Err(raw_err) => {
                            let (kind, friendly) = classify_appx_error(&raw_err);
                            let err_key = appx_error_i18n_key(kind);
                            if kind == "already-newer" {
                                send(
                                    &i18n_msg(
                                        "logStoreAppStatus",
                                        json!({ "app": app_name, "statusKey": err_key }),
                                        &format!("{app_name}: {friendly}"),
                                    ),
                                    "success",
                                    None,
                                );
                                return Ok(());
                            }
                            let short_err: String = clean_ps_output(&raw_err)
                                .lines()
                                .filter(|l| !l.trim().is_empty())
                                .take(2)
                                .collect::<Vec<_>>()
                                .join(" | ")
                                .chars()
                                .take(300)
                                .collect();
                            if !short_err.is_empty() {
                                send(
                                    &i18n_msg(
                                        "logStoreTechDetails",
                                        json!({ "detail": short_err }),
                                        &format!("Detalhes técnicos: {short_err}"),
                                    ),
                                    "error",
                                    None,
                                );
                            }
                            Err(i18n_msg(
                                "logStoreAppStatus",
                                json!({ "app": app_name, "statusKey": err_key }),
                                &format!("{app_name}: {friendly}"),
                            ))
                        }
                    }
                } else {
                    Err(i18n_msg(
                        "logUnknownPkg",
                        json!({ "pkg": pkg }),
                        &format!("Pacote desconhecido: {pkg}"),
                    ))
                }
            }
        }
    })();

    cleanup_temp_artifacts(&temp_base);

    match outcome {
        Ok(()) => json!({ "ok": true }),
        Err(msg) => {
            let (_, _, plain_err) = unpack_i18n_msg(&msg);
            send(&format_err_i18n(&msg), "error", None);
            json!({ "ok": false, "error": plain_err })
        }
    }
}

fn parse_dotted_ver(s: &str) -> (u32, u32, u32) {
    let mut it = s
        .split('.')
        .filter_map(|p| p.trim().parse::<u32>().ok());
    (
        it.next().unwrap_or(0),
        it.next().unwrap_or(0),
        it.next().unwrap_or(0),
    )
}

fn read_vc_runtime_ver(hklm: &RegKey, subkey: &str) -> Option<(u32, u32, u32)> {
    let key = hklm.open_subkey_with_flags(subkey, KEY_READ).ok()?;
    let installed: u32 = key.get_value("Installed").unwrap_or(0);
    if installed != 1 {
        return None;
    }
    let major: u32 = key.get_value("Major").unwrap_or(14);
    let minor: u32 = key.get_value("Minor").unwrap_or(0);
    let bld: u32 = key.get_value("Bld").unwrap_or(0);
    Some((major, minor, bld))
}

fn highest_local_dotnet10_sdk() -> Option<(u32, u32, u32)> {
    let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_string());
    let sdk_dir = PathBuf::from(pf).join("dotnet").join("sdk");
    let entries = fs::read_dir(sdk_dir).ok()?;
    entries
        .flatten()
        .filter_map(|e| {
            if !e.path().is_dir() {
                return None;
            }
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("10.") {
                let parsed = parse_dotted_ver(&name);
                if parsed.0 == 10 {
                    return Some(parsed);
                }
            }
            None
        })
        .max()
}

fn parse_java_update_from_version(s: &str) -> Option<u32> {
    let rx = Regex::new(r"(?i)1\.8\.0_(\d+)").unwrap();
    rx.captures(s)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<u32>().ok())
}

fn parse_java_update_from_html(html: &str) -> Option<u32> {
    let rx = Regex::new(r"(?i)(?:Version|Vers[aã]o)\s+8\s+(?:Update|Atualiza[cç][aã]o)\s+(\d+)").unwrap();
    rx.captures_iter(html)
        .filter_map(|c| c.get(1)?.as_str().parse::<u32>().ok())
        .max()
}

fn local_java_update_num() -> Option<u32> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let mut best: Option<u32> = None;
    let mut bump = |v: u32| {
        best = Some(best.map_or(v, |cur| cur.max(v)));
    };

    for sub in [
        r"SOFTWARE\JavaSoft\Java Runtime Environment",
        r"SOFTWARE\JavaSoft\JRE",
    ] {
        if let Ok(k) = hklm.open_subkey_with_flags(sub, KEY_READ) {
            if let Ok(cv) = k.get_value::<String, _>("CurrentVersion") {
                bump(parse_java_update_from_version(&cv).unwrap_or(0));
            }
            for subname in k.enum_keys().flatten() {
                if let Some(upd) = parse_java_update_from_version(&subname) {
                    bump(upd);
                }
            }
        }
    }

    let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_string());
    if let Ok(entries) = fs::read_dir(PathBuf::from(pf).join("Java")) {
        for e in entries.flatten() {
            if e.path().is_dir() {
                let name = e.file_name().to_string_lossy().to_string();
                bump(parse_java_update_from_version(&name).unwrap_or(0));
            }
        }
    }
    best
}

fn parse_vc_latest_triplet(release_body: &str) -> Option<(u32, u32, u32)> {
    let rx = Regex::new(r"\b(14)\.(\d{2})\.(\d{5})\b").unwrap();
    rx.captures_iter(release_body)
        .filter_map(|cap| {
            let maj = cap.get(1)?.as_str().parse::<u32>().ok()?;
            let min = cap.get(2)?.as_str().parse::<u32>().ok()?;
            let bld = cap.get(3)?.as_str().parse::<u32>().ok()?;
            Some((maj, min, bld))
        })
        .max()
}

fn probe_local_store_and_openal(read_openal_ver: bool) -> (HashSet<String>, Option<(u32, u32, u32)>) {
    let openal_snippet = if read_openal_ver {
        "; foreach ($p in @(\"$env:SystemRoot\\System32\\OpenAL32.dll\", \"$env:SystemRoot\\SysWOW64\\OpenAL32.dll\")) { if (Test-Path $p) { $fv = [System.Diagnostics.FileVersionInfo]::GetVersionInfo($p).FileVersion; if ($fv) { \"OPENAL|$fv\" } } }"
    } else {
        ""
    };
    let ps_cmd = format!(
        "$names = @('Microsoft.GamingApp','Microsoft.GamingServices','Microsoft.XboxGamingOverlay','Microsoft.XboxGameOverlay','Microsoft.Xbox.TCUI','Microsoft.XboxIdentityProvider','Microsoft.XboxDevices'); Get-AppxPackage | Where-Object {{ $names -contains $_.Name }} | Select-Object -ExpandProperty Name{openal_snippet}"
    );
    let res = run_command_hidden(
        "powershell.exe",
        &["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps_cmd],
        8_000,
    );
    let mut set = HashSet::new();
    let mut openal_ver: Option<(u32, u32, u32)> = None;
    if res.code == 0 {
        for line in res.stdout.lines() {
            let t = line.trim();
            if t.is_empty() {
                continue;
            }
            if let Some(raw_ver) = t.strip_prefix("OPENAL|") {
                let parsed = parse_dotted_ver(raw_ver);
                if parsed != (0, 0, 0) {
                    openal_ver = Some(openal_ver.map_or(parsed, |cur| cur.max(parsed)));
                }
            } else {
                set.insert(t.to_ascii_lowercase());
            }
        }
    }
    (set, openal_ver)
}

fn resolve_openal_status(
    has_openal_64: bool,
    missing_openal_32: bool,
    dll_ver: Option<(u32, u32, u32)>,
    recorded_ver: Option<(u32, u32, u32)>,
    remote_ver: Option<(u32, u32, u32)>,
) -> &'static str {
    if !has_openal_64 {
        return "install";
    }
    if missing_openal_32 {
        return "update";
    }
    let effective_local = match (dll_ver, recorded_ver) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    };
    match (effective_local, remote_ver) {
        (Some(loc), Some(rem)) if rem > loc => "update",
        _ => "installed",
    }
}

/// Checks local installation status (`installed`, `update`, or `install`) for all 14 runtime/Store packages.
pub fn check_packages_status() -> Value {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    let system32 = PathBuf::from(&sys_root).join("System32");
    let syswow64 = PathBuf::from(&sys_root).join("SysWOW64");

    // 1. DirectX End-User Runtime (d3dx9_43 + XInput1_3)
    let directx = if system32.join("d3dx9_43.dll").exists() && system32.join("XInput1_3.dll").exists()
    {
        "installed"
    } else {
        "install"
    };

    // 2. OpenAL 1.1 presence check (version checked against kcat/openal-soft below)
    let has_openal_64 = system32.join("OpenAL32.dll").exists();
    let missing_openal_32 = syswow64.exists() && !syswow64.join("OpenAL32.dll").exists();

    // 3. .NET Framework 4.8.1 (Release >= 533320)
    let netframework = match hklm
        .open_subkey_with_flags(r"SOFTWARE\Microsoft\NET Framework Setup\NDP\v4\Full", KEY_READ)
        .and_then(|k| k.get_value::<u32, _>("Release"))
    {
        Ok(rel) if rel >= 533_320 => "installed",
        Ok(rel) if rel >= 378_389 => "update",
        _ => "install",
    };

    // 4. XNA Framework 4.0
    let xna = if hklm
        .open_subkey_with_flags(
            r"SOFTWARE\Classes\Installer\Products\0AA7CFB2C445A3E47869763FEB56B59E",
            KEY_READ,
        )
        .is_ok()
        || hklm
            .open_subkey_with_flags(
                r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\{2BFC7AA0-544C-4E3A-8796-67F3BE655BE9}",
                KEY_READ,
            )
            .is_ok()
    {
        "installed"
    } else {
        "install"
    };

    // 5. Local versions for Java, Visual C++ AIO, and .NET 10 SDK
    let local_java = local_java_update_num();
    let vc_x64 = read_vc_runtime_ver(&hklm, r"SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64");
    let vc_x86 = read_vc_runtime_ver(
        &hklm,
        r"SOFTWARE\WOW6432Node\Microsoft\VisualStudio\14.0\VC\Runtimes\x86",
    );
    let local_dotnet = highest_local_dotnet10_sdk();

    // 6. Probe Store apps + local OpenAL version concurrently with fast (4s) upstream release checks
    let need_remote = vc_x64.is_some()
        || local_dotnet.is_some()
        || (has_openal_64 && !missing_openal_32)
        || local_java.is_some();
    let fast_client = if need_remote {
        build_http_client(4).ok()
    } else {
        None
    };

    let ((store_set, local_openal), remote_vc, remote_dotnet, remote_openal, remote_java) =
        std::thread::scope(|s| {
            let store_h = s.spawn(|| probe_local_store_and_openal(has_openal_64));
            let vc_h = s.spawn(|| {
                let c = fast_client.as_ref()?;
                vc_x64?;
                http_get_github_json(
                    c,
                    "https://api.github.com/repos/abbodi1406/vcredist/releases/latest",
                )
                .ok()
                .and_then(|j| j["body"].as_str().and_then(parse_vc_latest_triplet))
            });
            let dn_h = s.spawn(|| {
                let c = fast_client.as_ref()?;
                local_dotnet?;
                http_get_html(c, "https://dotnet.microsoft.com/pt-br/download/dotnet/10.0")
                    .ok()
                    .and_then(|html| parse_dotnet_sdk_versions(&html).into_iter().next())
                    .map(|ver| parse_dotted_ver(&ver))
            });
            let oal_h = s.spawn(|| {
                let c = fast_client.as_ref()?;
                if !has_openal_64 || missing_openal_32 {
                    return None;
                }
                http_get_github_json(
                    c,
                    "https://api.github.com/repos/kcat/openal-soft/releases/latest",
                )
                .ok()
                .and_then(|j| {
                    let tag = j["tag_name"].as_str()?.trim_start_matches(['v', 'V']);
                    let parsed = parse_dotted_ver(tag);
                    (parsed != (0, 0, 0)).then_some(parsed)
                })
            });
            let java_h = s.spawn(|| {
                let c = fast_client.as_ref()?;
                local_java?;
                http_get_html(c, "https://www.java.com/en/download/manual.jsp")
                    .ok()
                    .and_then(|html| parse_java_update_from_html(&html))
            });

            (
                store_h.join().unwrap_or_default(),
                vc_h.join().unwrap_or(None),
                dn_h.join().unwrap_or(None),
                oal_h.join().unwrap_or(None),
                java_h.join().unwrap_or(None),
            )
        });

    let recorded_openal = if has_openal_64 && !missing_openal_32 {
        hklm.open_subkey_with_flags(r"SOFTWARE\Regirako\EssentialPack", KEY_READ)
            .and_then(|k| k.get_value::<String, _>("OpenALVersion"))
            .ok()
            .map(|v| parse_dotted_ver(v.trim_start_matches(['v', 'V'])))
            .filter(|v| *v != (0, 0, 0))
    } else {
        None
    };

    let openal = resolve_openal_status(
        has_openal_64,
        missing_openal_32,
        local_openal,
        recorded_openal,
        remote_openal,
    );

    let java = match local_java {
        None => "install",
        Some(loc) => match remote_java {
            Some(rem) if loc > 0 && rem > loc => "update",
            _ => "installed",
        },
    };

    let vcredist = match (vc_x64, vc_x86) {
        (None, None) => "install",
        (Some(_), None) | (None, Some(_)) => "update",
        (Some(x64), Some(x86)) => {
            let min_local = x64.min(x86);
            match remote_vc {
                Some(rem) if rem > min_local => "update",
                _ => "installed",
            }
        }
    };

    let dotnetsdk = match local_dotnet {
        None => "install",
        Some(loc) => match remote_dotnet {
            Some(rem) if rem > loc => "update",
            _ => "installed",
        },
    };

    // 7. Store apps from Get-AppxPackage pass above
    let store_state = |pkg_family: &str| -> &'static str {
        if store_set.contains(&pkg_family.to_ascii_lowercase()) {
            "installed"
        } else {
            "install"
        }
    };

    json!({
        "directx": directx,
        "vcredist": vcredist,
        "netframework": netframework,
        "dotnetsdk": dotnetsdk,
        "xna": xna,
        "openal": openal,
        "java": java,
        "xbox": store_state("Microsoft.GamingApp"),
        "gamingservices": store_state("Microsoft.GamingServices"),
        "gamebar": store_state("Microsoft.XboxGamingOverlay"),
        "gamebarplugin": store_state("Microsoft.XboxGameOverlay"),
        "xboxtcui": store_state("Microsoft.Xbox.TCUI"),
        "xboxidentity": store_state("Microsoft.XboxIdentityProvider"),
        "xboxdevices": store_state("Microsoft.XboxDevices"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_appx_errors() {
        assert_eq!(classify_appx_error("error 0x80073D06 higher version").0, "already-newer");
        assert_eq!(classify_appx_error("0x80073CF3 missing dependencies").0, "missing-deps");
        assert_eq!(classify_appx_error("0x80073D02 em uso").0, "in-use");
    }

    #[test]
    fn parses_java_offline_64_anchor() {
        let html = r#"
            <a title="Download do software Java para Windows Off-line" href="https://javadl.oracle.com/webapps/download/AutoDL?BundleId=111">Windows Off-line</a>
            <a title="Download do software Java para Windows (64 bits)" href="https://javadl.oracle.com/webapps/download/AutoDL?BundleId=254205">Windows Off-line (64 bits)</a>
        "#;
        assert_eq!(
            parse_java_offline_64_url(html).as_deref(),
            Some("https://javadl.oracle.com/webapps/download/AutoDL?BundleId=254205")
        );
    }

    #[test]
    fn unescapes_store_links_and_picks_latest_bundle_with_x64_deps() {
        let html = r#"
            <a href="http://tlu.dl.delivery.mp.microsoft.com/file?P1=1&amp;P2=404&amp;P4=abc">Microsoft.XboxGamingOverlay_1.16.1012.0_neutral_~_8wekyb3d8bbwe.appxbundle</a>
            <a href="http://tlu.dl.delivery.mp.microsoft.com/file?P1=2&amp;P2=404&amp;P4=def">Microsoft.XboxGamingOverlay_7.326.11042.0_neutral_~_8wekyb3d8bbwe.appxbundle</a>
            <a href="http://tlu.dl.delivery.mp.microsoft.com/file?P1=3&amp;P2=404">Microsoft.VCLibs.140.00_14.0.33519.0_arm64__8wekyb3d8bbwe.appx</a>
            <a href="http://tlu.dl.delivery.mp.microsoft.com/file?P1=4&amp;P2=404">Microsoft.VCLibs.140.00_14.0.33519.0_x64__8wekyb3d8bbwe.appx</a>
            <a href="http://tlu.dl.delivery.mp.microsoft.com/file?P1=5&amp;P2=404">Microsoft.VCLibs.140.00_14.0.30704.0_x64__8wekyb3d8bbwe.appx</a>
            <a href="http://tlu.dl.delivery.mp.microsoft.com/file?P1=6&amp;P2=404">Microsoft.UI.Xaml.2.8_8.2501.31001.0_x64__8wekyb3d8bbwe.appx</a>
            <a href="http://tlu.dl.delivery.mp.microsoft.com/file?P1=7">ignored.BlockMap</a>
        "#;
        let links = parse_store_html_links(html);
        assert!(links.iter().all(|(u, _)| !u.contains("&amp;")));
        assert_eq!(links.len(), 6);

        let log = |_: &str, _: &str, _: Option<&str>| {};
        let (best_url, best_name) = pick_best_package(&links, &log).unwrap();
        assert_eq!(
            best_name,
            "Microsoft.XboxGamingOverlay_7.326.11042.0_neutral_~_8wekyb3d8bbwe.appxbundle"
        );
        assert!(best_url.contains("P1=2&P2=404&P4=def"));

        let deps = pick_store_dependencies(&links, &best_name);
        let dep_names: Vec<&str> = deps.iter().map(|(_, f)| f.as_str()).collect();
        assert_eq!(
            dep_names,
            vec![
                "Microsoft.UI.Xaml.2.8_8.2501.31001.0_x64__8wekyb3d8bbwe.appx",
                "Microsoft.VCLibs.140.00_14.0.33519.0_x64__8wekyb3d8bbwe.appx",
            ]
        );

        let id_links = vec![
            (
                "http://a".to_string(),
                "Microsoft.XboxIdentityProvider_12.130.16001.0_neutral_~_8wekyb3d8bbwe.appxbundle"
                    .to_string(),
            ),
            (
                "http://b".to_string(),
                "Microsoft.XboxIdentityProvider_2017.523.613.1000_neutral_~_8wekyb3d8bbwe.appxbundle"
                    .to_string(),
            ),
        ];
        assert!(pick_best_package(&id_links, &log)
            .unwrap()
            .1
            .contains("_12.130.16001.0_"));
    }

    #[test]
    fn decodes_utf16le_msi_log_and_extracts_error_1316() {
        let msg = "MSI (s): Product: Microsoft XNA -- Error 1316. The specified account already exists.\r\n";
        let mut bytes = vec![0xFFu8, 0xFEu8];
        for unit in msg.encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        let decoded = decode_msi_log(&bytes);
        assert!(decoded.contains("Error 1316."));
        let tmp = std::env::temp_dir().join(format!("regirako_test_msi_{}.log", now_millis()));
        fs::write(&tmp, &bytes).unwrap();
        let extracted = extract_msi_log_error(&tmp).unwrap();
        let _ = fs::remove_file(&tmp);
        assert!(extracted.contains("Error 1316."));
    }

    #[test]
    fn parses_vc_triplet_and_dotnet_versions() {
        assert_eq!(parse_dotted_ver("10.0.102"), (10, 0, 102));
        assert_eq!(parse_dotted_ver("1.25.1.0 "), (1, 25, 1));
        assert_eq!(
            parse_vc_latest_triplet("Updated VC++ 2022 runtime to 14.42.34433.0"),
            Some((14, 42, 34433))
        );
        let html = r#"<a href="/pt-br/download/dotnet/thank-you/sdk-10.0.101-windows-x64-installer"></a><a href="/pt-br/download/dotnet/thank-you/sdk-10.0.103-windows-x64-installer"></a>"#;
        assert_eq!(parse_dotnet_sdk_versions(html), vec!["10.0.103", "10.0.101"]);
    }

    #[test]
    fn parses_java_update_versions() {
        assert_eq!(parse_java_update_from_version("1.8.0_513"), Some(513));
        assert_eq!(parse_java_update_from_version("jre1.8.0_421"), Some(421));
        assert_eq!(
            parse_java_update_from_html("<h4 class=\"sub\">Recommended Version 8 Update 513</h4>"),
            Some(513)
        );
    }

    #[test]
    fn resolves_openal_status_across_mismatched_arch_dlls() {
        assert_eq!(
            resolve_openal_status(false, false, None, None, Some((1, 25, 2))),
            "install"
        );
        assert_eq!(
            resolve_openal_status(true, true, Some((1, 25, 2)), None, Some((1, 25, 2))),
            "update"
        );
        // 1.25.1 installed on both x64 and x86 while 1.25.2 is released -> update
        assert_eq!(
            resolve_openal_status(true, false, Some((1, 25, 1)), None, Some((1, 25, 2))),
            "update"
        );
        // Upstream zip 1.25.2 left Win64 OpenAL32.dll at 1.25.1 while Win32 is 1.25.2 -> max yields 1.25.2 -> installed
        assert_eq!(
            resolve_openal_status(true, false, Some((1, 25, 2)), None, Some((1, 25, 2))),
            "installed"
        );
        // Recorded tag fallback protects against releases where both DLL headers stay stale
        assert_eq!(
            resolve_openal_status(
                true,
                false,
                Some((1, 25, 1)),
                Some((1, 25, 2)),
                Some((1, 25, 2))
            ),
            "installed"
        );
    }
}
