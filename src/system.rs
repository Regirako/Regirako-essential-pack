use crate::assets::REGIRAKO_PNG;
use regex::Regex;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::io::Read;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use windows_sys::Win32::Globalization::{MultiByteToWideChar, CP_OEMCP};
use windows_sys::Win32::UI::Shell::{IsUserAnAdmin, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, MB_ICONWARNING, MB_OK, SW_SHOWNORMAL,
};
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ};
use winreg::RegKey;
use winrt_notification::{IconCrop, Toast};

pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const HIGH_PERFORMANCE_GUID: &str = "e9a42b02-d5df-448d-aa00-03f14749eb61";
const BALANCED_GUID: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
const POWER_SAVER_GUID: &str = "a1841308-3541-4fab-bc81-f71556f20b4a";
const APP_USER_MODEL_ID: &str = "com.regirako.essentialpack";
const I18N_MARKER: &str = "@@I18N@@";

/// Encodes a localizable log/error message (`key` + `vars`) alongside a fallback string.
pub fn i18n_msg(key: &str, vars: Value, fallback: &str) -> String {
    let payload = json!({
        "key": key,
        "vars": vars,
        "fallback": fallback,
    });
    format!("{I18N_MARKER}{payload}")
}

/// Unpacks an `i18n_msg` payload into `(optional_key, optional_vars, fallback_text)`.
pub fn unpack_i18n_msg(raw: &str) -> (Option<String>, Option<Value>, String) {
    if let Some(json_str) = raw.strip_prefix(I18N_MARKER) {
        if let Ok(v) = serde_json::from_str::<Value>(json_str) {
            let key = v["key"].as_str().map(|s| s.to_string());
            let vars = v.get("vars").cloned().filter(|x| x.is_object());
            let fallback = v["fallback"].as_str().unwrap_or(raw).to_string();
            return (key, vars, fallback);
        }
    }
    (None, None, raw.to_string())
}

/// Wraps a message (encoded with `i18n_msg` or plain text) inside a localized error prefix.
pub fn format_err_i18n(msg: &str) -> String {
    let (key_opt, vars_opt, fallback) = unpack_i18n_msg(msg);
    if let Some(key) = key_opt {
        i18n_msg(
            "logErrNested",
            json!({
                "innerKey": key,
                "innerVars": vars_opt.unwrap_or_else(|| json!({})),
            }),
            &format!("Erro: {fallback}"),
        )
    } else {
        i18n_msg(
            "logErrMsg",
            json!({ "msg": fallback }),
            &format!("Erro: {fallback}"),
        )
    }
}

fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Real synchronous Windows Administrator privilege check.
pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

pub fn show_admin_warning_dialog() {
    let text = to_wide_null("Este programa precisa ser executado como Administrador.");
    let caption = to_wide_null("Permissão de Administrador");
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            caption.as_ptr(),
            MB_OK | MB_ICONWARNING,
        );
    }
}

pub fn open_external(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") && !trimmed.starts_with("http://") {
        return Err("URL inválida".to_string());
    }
    let op = to_wide_null("open");
    let target = to_wide_null(trimmed);
    let res = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if (res as isize) <= 32 {
        return Err("Falha ao abrir link no navegador".to_string());
    }
    Ok(())
}

/// Decodes console command bytes preferring UTF-8, falling back to the system OEM codepage.
pub fn decode_console_bytes(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    unsafe {
        let len = MultiByteToWideChar(
            CP_OEMCP,
            0,
            bytes.as_ptr(),
            bytes.len() as i32,
            std::ptr::null_mut(),
            0,
        );
        if len <= 0 {
            return String::from_utf8_lossy(bytes).into_owned();
        }
        let mut wide = vec![0u16; len as usize];
        let written = MultiByteToWideChar(
            CP_OEMCP,
            0,
            bytes.as_ptr(),
            bytes.len() as i32,
            wide.as_mut_ptr(),
            len,
        );
        if written <= 0 {
            return String::from_utf8_lossy(bytes).into_owned();
        }
        String::from_utf16_lossy(&wide[..written as usize])
    }
}

pub struct CmdResult {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
    #[allow(dead_code)]
    pub killed: bool,
}

pub fn run_command_hidden(cmd: &str, args: &[&str], timeout_ms: u64) -> CmdResult {
    let mut command = Command::new(cmd);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW);

    let mut child = match command.spawn() {
        Ok(c) => c,
        Err(e) => {
            return CmdResult {
                code: -1,
                stdout: String::new(),
                stderr: e.to_string(),
                killed: false,
            };
        }
    };

    let stdout_handle = child.stdout.take().map(|mut pipe| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            buf
        })
    });

    let stderr_handle = child.stderr.take().map(|mut pipe| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            buf
        })
    });

    let deadline = Instant::now() + Duration::from_millis(timeout_ms.max(1000));
    let mut killed = false;
    let mut exit_code = -1;

    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                exit_code = status.code().unwrap_or(-1);
                break;
            }
            Ok(None) => {
                if Instant::now() >= deadline {
                    killed = true;
                    let _ = child.kill();
                    let _ = child.wait();
                    break;
                }
                std::thread::sleep(Duration::from_millis(35));
            }
            Err(_) => {
                let _ = child.kill();
                break;
            }
        }
    }

    let stdout_bytes = stdout_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    let stderr_bytes = stderr_handle
        .and_then(|h| h.join().ok())
        .unwrap_or_default();

    let stdout = decode_console_bytes(&stdout_bytes);
    let mut stderr = decode_console_bytes(&stderr_bytes);
    if killed && stderr.is_empty() {
        stderr = "timeout".to_string();
    }

    CmdResult {
        code: exit_code,
        stdout,
        stderr,
        killed,
    }
}

pub fn notify(title: Option<&str>, body: &str) -> Result<(), String> {
    let icon_path = std::env::temp_dir().join("regirako_notify_icon.png");
    if !icon_path.exists() {
        let _ = fs::write(&icon_path, REGIRAKO_PNG);
    }

    // Register AppUserModelID in HKCU so Windows Toast shows "Regirako: Essential Pack"
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let aumid_subkey = format!(r"Software\Classes\AppUserModelId\{APP_USER_MODEL_ID}");
    let registered_aumid = if let Ok((key, _)) = hkcu.create_subkey(&aumid_subkey) {
        let _ = key.set_value("DisplayName", &"Regirako: Essential Pack");
        if icon_path.exists() {
            let _ = key.set_value("IconUri", &icon_path.to_string_lossy().as_ref());
        }
        true
    } else {
        false
    };

    let resolved_title = title
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Instalação concluída");

    let msg = if body.trim().is_empty() {
        "Regirako: Essential Pack"
    } else {
        body.trim()
    };

    let send_toast = |app_id: &str| {
        let mut toast = Toast::new(app_id)
            .title(resolved_title)
            .text1(msg);
        if icon_path.exists() {
            toast = toast.icon(&icon_path, IconCrop::Square, "Regirako");
        }
        toast.show()
    };

    if registered_aumid && send_toast(APP_USER_MODEL_ID).is_ok() {
        return Ok(());
    }
    let _ = send_toast(Toast::POWERSHELL_APP_ID);
    Ok(())
}

/// Reads the registered `PackageName` for an installed MSI compressed product GUID.
pub fn get_msi_registered_package_name(compressed_guid: &str) -> Option<String> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let subkey = format!(r"SOFTWARE\Classes\Installer\Products\{compressed_guid}\SourceList");
    let key = hklm.open_subkey_with_flags(&subkey, KEY_READ).ok()?;
    let pkg: String = key.get_value("PackageName").ok()?;
    let clean = Path::new(pkg.trim()).file_name()?.to_string_lossy().to_string();
    if clean.is_empty() {
        None
    } else {
        Some(clean)
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct GpuEntry {
    name: String,
    vendor: String,
    driver: String,
    driver_date: String,
    vram: u64,
    pnp: String,
}

fn is_virtual_display_adapter(g: &GpuEntry) -> bool {
    let hay = format!("{} {} {}", g.name, g.vendor, g.pnp).to_lowercase();
    let virtual_markers = [
        "parsec",
        "virtual display",
        "virtual desktop",
        "spacedesk",
        "sunshine",
        "iddcx",
        "indirect display",
        "rdp",
        "citrix",
        "luminon",
        "amyuni",
        "microsoft basic display",
        "microsoft remote display",
        "tightvnc",
        "mirage driver",
        "splashtop",
    ];
    if virtual_markers.iter().any(|m| hay.contains(m)) {
        return true;
    }

    let pnp_upper = g.pnp.trim().to_ascii_uppercase();
    !pnp_upper.is_empty() && (pnp_upper.starts_with(r"ROOT\") || pnp_upper.starts_with(r"SWD\"))
}

fn filter_physical_gpus(gpus: Vec<GpuEntry>) -> Vec<GpuEntry> {
    let physical: Vec<GpuEntry> = gpus
        .iter()
        .filter(|g| !is_virtual_display_adapter(g))
        .cloned()
        .collect();
    if physical.is_empty() {
        gpus
    } else {
        physical
    }
}

pub fn detect_gpu() -> Value {
    let ps_cmd = "[Console]::OutputEncoding=[System.Text.Encoding]::UTF8; Get-CimInstance Win32_VideoController | Select-Object Name, AdapterCompatibility, DriverVersion, DriverDate, AdapterRAM, PNPDeviceID | ConvertTo-Json -Compress";
    let ps_res = run_command_hidden(
        "powershell.exe",
        &["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", ps_cmd],
        15_000,
    );

    let mut gpus: Vec<GpuEntry> = Vec::new();
    let trimmed = ps_res.stdout.trim();
    if ps_res.code == 0 && !trimmed.is_empty() {
        if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
            let items: Vec<Value> = match val {
                Value::Array(arr) => arr,
                obj @ Value::Object(_) => vec![obj],
                _ => Vec::new(),
            };
            for g in items {
                gpus.push(GpuEntry {
                    name: g["Name"].as_str().unwrap_or("").to_string(),
                    vendor: g["AdapterCompatibility"].as_str().unwrap_or("").to_string(),
                    driver: g["DriverVersion"].as_str().unwrap_or("").to_string(),
                    driver_date: g["DriverDate"].as_str().unwrap_or("").to_string(),
                    vram: g["AdapterRAM"].as_u64().unwrap_or(0),
                    pnp: g["PNPDeviceID"].as_str().unwrap_or("").to_string(),
                });
            }
        }
    }

    if gpus.is_empty() {
        let wmic = run_command_hidden("wmic", &["path", "win32_VideoController", "get", "name"], 10_000);
        if wmic.code == 0 {
            for line in wmic.stdout.lines() {
                let l = line.trim();
                if !l.is_empty() && !l.eq_ignore_ascii_case("name") {
                    gpus.push(GpuEntry {
                        name: l.to_string(),
                        vendor: String::new(),
                        driver: String::new(),
                        driver_date: String::new(),
                        vram: 0,
                        pnp: String::new(),
                    });
                }
            }
        }
    }

    gpus = filter_physical_gpus(gpus);

    let mut vendors: Vec<String> = Vec::new();
    let mut push_vendor = |v: &str| {
        if !vendors.iter().any(|x| x == v) {
            vendors.push(v.to_string());
        }
    };

    for g in &gpus {
        let hay = format!("{} {} {}", g.name, g.vendor, g.pnp).to_lowercase();
        if hay.contains("nvidia")
            || hay.contains("geforce")
            || hay.contains("quadro")
            || hay.contains("rtx")
            || hay.contains("gtx")
        {
            push_vendor("nvidia");
        }
        if hay.contains("amd")
            || hay.contains("radeon")
            || hay.contains("ati ")
            || hay.contains("ven_1002")
        {
            push_vendor("amd");
        }
        if hay.contains("intel") || hay.contains("ven_8086") {
            push_vendor("intel");
        }
    }

    let raw = gpus
        .iter()
        .map(|g| {
            let mut extras = Vec::new();
            if !g.vendor.is_empty()
                && !g.name.to_lowercase().contains(&g.vendor.to_lowercase())
            {
                extras.push(g.vendor.clone());
            }
            if !g.driver.is_empty() {
                extras.push(format!("driver {}", g.driver));
            }
            if extras.is_empty() {
                g.name.clone()
            } else {
                format!("{} ({})", g.name, extras.join(" • "))
            }
        })
        .collect::<Vec<_>>()
        .join(" | ");

    json!({
        "vendors": vendors,
        "raw": raw,
        "gpus": gpus
    })
}

fn is_high_perf_text(text: &str) -> bool {
    let lower = text.to_lowercase();
    if lower.contains(HIGH_PERFORMANCE_GUID) {
        return true;
    }
    let rx = Regex::new(
        r"(?i)high performance|alto desempenho|rendimiento alto|высокая производительность",
    )
    .unwrap();
    rx.is_match(text)
}

fn find_existing_high_performance_guid(list_output: &str) -> Option<String> {
    let name_rx = Regex::new(
        r"(?i)high performance|alto desempenho|rendimiento alto|высокая производительность",
    )
    .unwrap();
    let guid_rx =
        Regex::new(r"(?i)([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})").unwrap();

    for line in list_output.lines() {
        if name_rx.is_match(line) {
            if let Some(m) = guid_rx.find(line) {
                return Some(m.as_str().to_string());
            }
        }
    }
    if list_output.to_lowercase().contains(HIGH_PERFORMANCE_GUID) {
        return Some(HIGH_PERFORMANCE_GUID.to_string());
    }
    None
}

pub fn get_power_plan() -> Value {
    let r = run_command_hidden("powercfg.exe", &["/getactivescheme"], 10_000);
    if r.code != 0 || r.stdout.is_empty() {
        return json!({ "plan": "balanced", "raw": "" });
    }
    let lower = r.stdout.to_lowercase();
    let plan = if is_high_perf_text(&r.stdout) {
        "high"
    } else if lower.contains(POWER_SAVER_GUID) {
        "saver"
    } else {
        "balanced"
    };
    json!({ "plan": plan, "raw": r.stdout })
}

pub fn set_power_plan<F>(mode: &str, send: F) -> Value
where
    F: Fn(&str, &str),
{
    if mode == "high" {
        send(
            &i18n_msg(
                "logPowerApplyingHigh",
                json!({}),
                "Aplicando plano de energia: Alto Desempenho...",
            ),
            "info",
        );
        let active_before = run_command_hidden("powercfg.exe", &["/getactivescheme"], 10_000);
        if is_high_perf_text(&active_before.stdout) {
            send(
                &i18n_msg(
                    "logPowerAlreadyHigh",
                    json!({}),
                    "O sistema já está usando um plano de Alto Desempenho. Nada a fazer.",
                ),
                "success",
            );
            return json!({ "ok": true, "plan": "high" });
        }

        let list = run_command_hidden("powercfg.exe", &["/list"], 10_000);
        let guid = if let Some(existing) = find_existing_high_performance_guid(&list.stdout) {
            send(
                &i18n_msg(
                    "logPowerExistingGuid",
                    json!({ "guid": existing }),
                    &format!("Plano Alto Desempenho já existe no sistema (GUID: {existing}). Usando ele."),
                ),
                "info",
            );
            existing
        } else {
            send(
                &i18n_msg(
                    "logPowerNotFound",
                    json!({}),
                    "Plano Alto Desempenho não encontrado. Criando uma nova instância...",
                ),
                "info",
            );
            let dup = run_command_hidden(
                "powercfg.exe",
                &["-duplicatescheme", HIGH_PERFORMANCE_GUID],
                15_000,
            );
            let guid_rx = Regex::new(
                r"(?i)([0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12})",
            )
            .unwrap();
            if dup.code == 0 {
                if let Some(m) = guid_rx.find(&dup.stdout) {
                    let created = m.as_str().to_string();
                    send(
                        &i18n_msg(
                            "logPowerCreatedGuid",
                            json!({ "guid": created }),
                            &format!("Novo plano Alto Desempenho criado (GUID: {created})."),
                        ),
                        "info",
                    );
                    created
                } else {
                    let retry = run_command_hidden("powercfg.exe", &["/list"], 10_000);
                    find_existing_high_performance_guid(&retry.stdout)
                        .unwrap_or_else(|| HIGH_PERFORMANCE_GUID.to_string())
                }
            } else {
                let retry = run_command_hidden("powercfg.exe", &["/list"], 10_000);
                find_existing_high_performance_guid(&retry.stdout)
                    .unwrap_or_else(|| HIGH_PERFORMANCE_GUID.to_string())
            }
        };

        let set_res = run_command_hidden("powercfg.exe", &["/setactive", &guid], 15_000);
        if set_res.code != 0 {
            let detail = first_non_empty(&set_res.stderr, &set_res.stdout)
                .unwrap_or_else(|| format!("código {}", set_res.code));
            send(
                &i18n_msg(
                    "logPowerApplyErr",
                    json!({ "detail": detail }),
                    &format!("Erro ao aplicar plano: {detail}"),
                ),
                "error",
            );
            return json!({ "ok": false, "error": detail, "plan": "high" });
        }
        send(
            &i18n_msg(
                "logPowerHighSuccess",
                json!({}),
                "Plano de energia \"Alto Desempenho\" aplicado com sucesso.",
            ),
            "success",
        );
        return json!({ "ok": true, "plan": "high" });
    }

    send(
        &i18n_msg(
            "logPowerApplyingBalanced",
            json!({}),
            "Aplicando plano de energia: Equilibrado...",
        ),
        "info",
    );
    let set_res = run_command_hidden("powercfg.exe", &["/setactive", BALANCED_GUID], 15_000);
    if set_res.code != 0 {
        let detail = first_non_empty(&set_res.stderr, &set_res.stdout)
            .unwrap_or_else(|| format!("código {}", set_res.code));
        send(
            &i18n_msg(
                "logPowerApplyErr",
                json!({ "detail": detail }),
                &format!("Erro ao aplicar plano: {detail}"),
            ),
            "error",
        );
        return json!({ "ok": false, "error": detail, "plan": "balanced" });
    }
    send(
        &i18n_msg(
            "logPowerBalancedSuccess",
            json!({}),
            "Plano de energia \"Equilibrado\" aplicado com sucesso.",
        ),
        "success",
    );
    json!({ "ok": true, "plan": "balanced" })
}

fn first_non_empty(a: &str, b: &str) -> Option<String> {
    let at = a.trim();
    if !at.is_empty() {
        return Some(at.to_string());
    }
    let bt = b.trim();
    if !bt.is_empty() {
        return Some(bt.to_string());
    }
    None
}

const VISUAL_FX_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\VisualEffects";

pub fn get_visual_effects() -> Value {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let mode = match hkcu.open_subkey_with_flags(VISUAL_FX_SUBKEY, KEY_READ) {
        Ok(key) => match key.get_value::<u32, _>("VisualFXSetting") {
            Ok(2) => "performance",
            Ok(1) => "best-appearance",
            _ => "default",
        },
        Err(_) => "default",
    };
    json!({ "mode": mode })
}

pub fn set_visual_effects<F>(mode: &str, send: F) -> Value
where
    F: Fn(&str, &str),
{
    let is_perf = mode == "performance";
    let value: u32 = if is_perf { 2 } else { 0 };
    send(
        &i18n_msg(
            if is_perf {
                "logVisualApplyingPerf"
            } else {
                "logVisualApplyingDefault"
            },
            json!({}),
            if is_perf {
                "Ajustando efeitos visuais para: Modo Desempenho..."
            } else {
                "Ajustando efeitos visuais para: Modo Padrão..."
            },
        ),
        "info",
    );

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let result = hkcu
        .create_subkey(VISUAL_FX_SUBKEY)
        .and_then(|(key, _)| key.set_value("VisualFXSetting", &value));

    match result {
        Ok(()) => {
            send(
                &i18n_msg(
                    if is_perf {
                        "logVisualPerfSuccess"
                    } else {
                        "logVisualDefaultSuccess"
                    },
                    json!({}),
                    if is_perf {
                        "Efeitos visuais ajustados para \"Modo Desempenho\"."
                    } else {
                        "Efeitos visuais ajustados para \"Modo Padrão\"."
                    },
                ),
                "success",
            );
            json!({ "ok": true, "mode": mode })
        }
        Err(e) => {
            let msg = e.to_string();
            send(&format_err_i18n(&msg), "error");
            json!({ "ok": false, "error": msg, "mode": mode })
        }
    }
}

fn clean_dir_recursive(dir: &Path, freed: &mut u64, deleted: &mut u64, errors: &mut u64) {
    let Ok(entries) = fs::read_dir(dir) else {
        *errors += 1;
        return;
    };
    for entry_res in entries {
        let Ok(entry) = entry_res else {
            *errors += 1;
            continue;
        };
        let full = entry.path();
        let Ok(ft) = entry.file_type() else {
            *errors += 1;
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            clean_dir_recursive(&full, freed, deleted, errors);
            if fs::remove_dir(&full).is_err() {
                *errors += 1;
            }
        } else {
            let size = fs::metadata(&full).map(|m| m.len()).unwrap_or(0);
            if fs::remove_file(&full).is_ok() {
                *freed += size;
                *deleted += 1;
            } else {
                *errors += 1;
            }
        }
    }
}

pub fn clean_temp_files<F>(send: F) -> Value
where
    F: Fn(&str, &str),
{
    send(
        &i18n_msg(
            "logCleanTempStart",
            json!({}),
            "Iniciando limpeza permanente de arquivos temporários...",
        ),
        "info",
    );

    let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    let local_appdata = std::env::var("LOCALAPPDATA").unwrap_or_default();

    let mut raw_targets: Vec<PathBuf> = vec![
        std::env::temp_dir(),
        PathBuf::from(&system_root).join("Temp"),
    ];
    if !local_appdata.is_empty() {
        let base = PathBuf::from(&local_appdata);
        raw_targets.push(base.join("Temp"));
        raw_targets.push(base.join("Microsoft").join("Windows").join("INetCache"));
        raw_targets.push(base.join("Microsoft").join("Windows").join("WebCache"));
    }

    // Deduplicate paths (e.g. %TEMP% and %LOCALAPPDATA%\Temp usually resolve to the same folder).
    let mut seen: HashSet<String> = HashSet::new();
    let mut targets: Vec<PathBuf> = Vec::new();
    for t in raw_targets {
        let norm = fs::canonicalize(&t)
            .unwrap_or_else(|_| t.clone())
            .to_string_lossy()
            .to_lowercase();
        if seen.insert(norm) {
            targets.push(t);
        }
    }

    let mut total_freed: u64 = 0;
    let mut total_errors: u64 = 0;
    let mut total_deleted: u64 = 0;

    for dir in targets {
        if !dir.exists() {
            continue;
        }
        let dir_str = dir.display().to_string();
        send(
            &i18n_msg(
                "logCleanTempScanning",
                json!({ "dir": dir_str }),
                &format!("Analisando: {dir_str}"),
            ),
            "info",
        );

        if fs::read_dir(&dir).is_err() {
            send(
                &i18n_msg(
                    "logCleanTempReadErr",
                    json!({ "dir": dir_str }),
                    &format!("Não foi possível ler {dir_str}"),
                ),
                "error",
            );
            continue;
        }

        clean_dir_recursive(&dir, &mut total_freed, &mut total_deleted, &mut total_errors);
        send(
            &i18n_msg(
                "logCleanTempCleaned",
                json!({ "dir": dir_str }),
                &format!("Limpo: {dir_str}"),
            ),
            "success",
        );
    }

    let mb = format!("{:.2}", (total_freed as f64) / 1024.0 / 1024.0);
    send(
        &i18n_msg(
            "logCleanTempDone",
            json!({ "mb": mb, "deleted": total_deleted, "errors": total_errors }),
            &format!(
                "Limpeza concluída. {mb} MB liberados em {total_deleted} arquivos. {total_errors} arquivos em uso foram ignorados."
            ),
        ),
        "success",
    );

    json!({
        "ok": true,
        "freed": total_freed,
        "deleted": total_deleted,
        "errors": total_errors
    })
}

pub fn create_restore_point<F>(description: Option<&str>, send: F) -> Value
where
    F: Fn(&str, &str),
{
    let raw = description.unwrap_or("Regirako Restore Point");
    let safe: String = raw
        .replace(['"', '\''], "")
        .chars()
        .take(200)
        .collect();

    send(
        &i18n_msg(
            "logRestoreCreating",
            json!({}),
            "Criando ponto de restauração...",
        ),
        "info",
    );

    let ps_script = if is_admin() {
        format!(
            "Checkpoint-Computer -Description \"{safe}\" -RestorePointType \"MODIFY_SETTINGS\""
        )
    } else {
        format!(
            "Start-Process powershell -ArgumentList '-NoProfile','-Command','Checkpoint-Computer -Description \\\"{safe}\\\" -RestorePointType \\\"MODIFY_SETTINGS\\\"' -Verb RunAs -Wait"
        )
    };

    let res = run_command_hidden(
        "powershell.exe",
        &["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &ps_script],
        180_000,
    );

    if res.code != 0 {
        let err_msg = first_non_empty(&res.stderr, &res.stdout)
            .unwrap_or_else(|| format!("código {}", res.code));
        send(&format_err_i18n(&err_msg), "error");
        return json!({ "ok": false, "error": err_msg });
    }

    send(
        &i18n_msg(
            "logRestoreCreated",
            json!({}),
            "Ponto de restauração criado com sucesso.",
        ),
        "success",
    );
    json!({ "ok": true })
}

pub fn open_restore_tool() -> Value {
    let _ = Command::new("rstrui.exe")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    json!({ "ok": true })
}

fn launch_elevated_command(command_to_run: &str) -> Result<(), String> {
    Command::new("cmd.exe")
        .args(["/c", "start", "", "cmd.exe", "/k", command_to_run])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_millis(800));
    Ok(())
}

pub fn run_task<F>(task: &str, send: F) -> Value
where
    F: Fn(&str, &str),
{
    let (start_key, start_fallback, cmd_str, done_key, done_fallback) = match task {
        "sfc" => (
            "logTaskSfcStart",
            "Executando sfc /scannow em janela elevada...",
            "sfc /scannow",
            "logTaskSfcDone",
            "Comando sfc /scannow iniciado. Aguarde a conclusão na janela do CMD.",
        ),
        "dism" => (
            "logTaskDismStart",
            "Executando DISM /Online /Cleanup-Image /RestoreHealth em janela elevada...",
            "DISM /Online /Cleanup-Image /RestoreHealth",
            "logTaskDismDone",
            "Comando DISM iniciado. Aguarde a conclusão na janela do CMD.",
        ),
        "flushdns" => (
            "logTaskFlushdnsStart",
            "Executando ipconfig /flushdns em janela elevada...",
            "ipconfig /flushdns",
            "logTaskFlushdnsDone",
            "Comando ipconfig /flushdns iniciado. Aguarde a conclusão na janela do CMD.",
        ),
        _ => return json!({ "ok": true }),
    };

    send(&i18n_msg(start_key, json!({}), start_fallback), "info");
    match launch_elevated_command(cmd_str) {
        Ok(()) => {
            send(&i18n_msg(done_key, json!({}), done_fallback), "success");
            json!({ "ok": true })
        }
        Err(e) => {
            send(
                &i18n_msg(
                    "logTaskExecErr",
                    json!({ "err": e }),
                    &format!("Erro ao executar comando: {e}"),
                ),
                "error",
            );
            json!({ "ok": false, "error": e })
        }
    }
}

/// Checks whether the given path starts with a Windows PE 'MZ' header.
pub fn is_real_pe_executable(path: &Path) -> bool {
    let Ok(mut f) = fs::File::open(path) else {
        return false;
    };
    let mut magic = [0u8; 2];
    if f.read_exact(&mut magic).is_err() {
        return false;
    }
    magic == [0x4D, 0x5A]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_existing_high_perf_guid_across_languages() {
        let pt = "GUID do Esquema de Energia: 8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c  (Alto desempenho) *";
        assert_eq!(
            find_existing_high_performance_guid(pt).as_deref(),
            Some("8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c")
        );
        let en = "Power Scheme GUID: 8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c  (High performance)";
        assert_eq!(
            find_existing_high_performance_guid(en).as_deref(),
            Some("8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c")
        );
    }

    #[test]
    fn reads_gpu_and_visual_effects_cleanly() {
        let gpu = detect_gpu();
        assert!(gpu["vendors"].is_array());
        let vfx = get_visual_effects();
        assert!(vfx["mode"].is_string());
    }

    #[test]
    fn filters_virtual_display_adapters_when_physical_gpu_exists() {
        let gpus = vec![
            GpuEntry {
                name: "Parsec Virtual Display Adapter".to_string(),
                vendor: "Parsec Cloud, Inc.".to_string(),
                driver: "0.45.0.0".to_string(),
                driver_date: String::new(),
                vram: 0,
                pnp: r"ROOT\DISPLAY\0000".to_string(),
            },
            GpuEntry {
                name: "NVIDIA GeForce RTX 3060".to_string(),
                vendor: "NVIDIA".to_string(),
                driver: "32.0.16.2147".to_string(),
                driver_date: String::new(),
                vram: 0,
                pnp: r"PCI\VEN_10DE&DEV_2504".to_string(),
            },
        ];
        let filtered = filter_physical_gpus(gpus);
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].name, "NVIDIA GeForce RTX 3060");
    }

    #[test]
    fn encodes_and_unpacks_i18n_log_messages() {
        let encoded = i18n_msg("logTest", json!({ "pct": 42 }), "Baixando... 42%");
        let (k, v, f) = unpack_i18n_msg(&encoded);
        assert_eq!(k.as_deref(), Some("logTest"));
        assert_eq!(v.unwrap()["pct"], 42);
        assert_eq!(f, "Baixando... 42%");

        let wrapped = format_err_i18n(&encoded);
        let (wk, wv, wf) = unpack_i18n_msg(&wrapped);
        assert_eq!(wk.as_deref(), Some("logErrNested"));
        assert_eq!(wv.unwrap()["innerKey"], "logTest");
        assert_eq!(wf, "Erro: Baixando... 42%");

        let (pk, pv, pf) = unpack_i18n_msg("raw OS error");
        assert!(pk.is_none() && pv.is_none() && pf == "raw OS error");
    }
}
