use crate::installers;
use crate::system;
use crate::updater;
use serde_json::{json, Value};
use std::time::Duration;
use tao::event_loop::EventLoopProxy;

#[derive(Debug)]
pub enum AppEvent {
    IpcResponse {
        id: u64,
        ok: bool,
        payload_json: String,
    },
    EmitEvent {
        channel: &'static str,
        payload_json: String,
    },
    ExitApp,
}

pub const INIT_SCRIPT: &str = r#"
(() => {
  const pending = new Map();
  const listeners = {
    'install-progress': [],
    'task-progress': [],
    'backup-progress': [],
    'update-progress': []
  };
  let nextId = 1;

  window.__rustReply = (id, ok, payload) => {
    const entry = pending.get(id);
    if (!entry) return;
    pending.delete(id);
    if (ok) entry.resolve(payload);
    else entry.reject(new Error(typeof payload === 'string' ? payload : JSON.stringify(payload)));
  };

  window.__rustEmit = (channel, data) => {
    const list = listeners[channel];
    if (!list) return;
    for (const cb of list) {
      try { cb(data); } catch (_) {}
    }
  };

  function invoke(cmd, payload = null) {
    return new Promise((resolve, reject) => {
      const id = nextId++;
      pending.set(id, { resolve, reject });
      window.ipc.postMessage(JSON.stringify({ id, cmd, payload }));
    });
  }

  window.api = {
    getVersion: () => invoke('get-version'),
    getAdminStatus: () => invoke('get-admin-status'),
    checkUpdate: () => invoke('check-update'),
    applyUpdate: (payload) => invoke('apply-update', payload),
    openExternal: (url) => invoke('open-external', url),
    installPackage: (pkg) => invoke('install-package', pkg),
    runTask: (task) => invoke('run-task', task),
    getPowerPlan: () => invoke('get-power-plan'),
    setPowerPlan: (mode) => invoke('set-power-plan', mode),
    getVisualEffects: () => invoke('get-visual-effects'),
    setVisualEffects: (mode) => invoke('set-visual-effects', mode),
    cleanTempFiles: () => invoke('clean-temp-files'),
    detectGpu: () => invoke('detect-gpu'),
    checkPackagesStatus: () => invoke('check-packages-status'),
    createRestorePoint: (description) => invoke('create-restore-point', description),
    openRestoreTool: () => invoke('open-restore-tool'),
    notify: (payload) => invoke('notify', payload),
    onInstallProgress: (cb) => { if (typeof cb === 'function') listeners['install-progress'].push(cb); },
    onTaskProgress: (cb) => { if (typeof cb === 'function') listeners['task-progress'].push(cb); },
    onBackupProgress: (cb) => { if (typeof cb === 'function') listeners['backup-progress'].push(cb); },
    onUpdateProgress: (cb) => { if (typeof cb === 'function') listeners['update-progress'].push(cb); }
  };
})();
"#;

fn send_reply(proxy: &EventLoopProxy<AppEvent>, id: u64, value: Value) {
    let _ = proxy.send_event(AppEvent::IpcResponse {
        id,
        ok: true,
        payload_json: value.to_string(),
    });
}

fn send_error(proxy: &EventLoopProxy<AppEvent>, id: u64, msg: &str) {
    let _ = proxy.send_event(AppEvent::IpcResponse {
        id,
        ok: false,
        payload_json: Value::String(msg.to_string()).to_string(),
    });
}

fn emit_event(proxy: &EventLoopProxy<AppEvent>, channel: &'static str, payload: Value) {
    let _ = proxy.send_event(AppEvent::EmitEvent {
        channel,
        payload_json: payload.to_string(),
    });
}

fn build_log_event(mut obj: Value, raw_msg: &str) -> Value {
    let (msg_key, msg_vars, fallback) = system::unpack_i18n_msg(raw_msg);
    if let Some(map) = obj.as_object_mut() {
        map.insert("msg".to_string(), Value::String(fallback));
        if let Some(k) = msg_key {
            map.insert("msgKey".to_string(), Value::String(k));
        }
        if let Some(v) = msg_vars {
            map.insert("msgVars".to_string(), v);
        }
    }
    obj
}

pub fn handle_ipc_message(raw_body: &str, proxy: EventLoopProxy<AppEvent>) {
    let Ok(msg) = serde_json::from_str::<Value>(raw_body) else {
        return;
    };
    let Some(id) = msg["id"].as_u64() else {
        return;
    };
    let cmd = msg["cmd"].as_str().unwrap_or("").to_string();
    let payload = msg["payload"].clone();

    match cmd.as_str() {
        "get-version" => {
            send_reply(&proxy, id, Value::String(updater::CURRENT_VERSION.to_string()));
            return;
        }
        "get-admin-status" => {
            send_reply(&proxy, id, Value::Bool(system::is_admin()));
            return;
        }
        "open-external" => {
            let url = payload.as_str().unwrap_or("");
            match system::open_external(url) {
                Ok(()) => send_reply(&proxy, id, json!({ "ok": true })),
                Err(e) => send_reply(&proxy, id, json!({ "ok": false, "error": e })),
            }
            return;
        }
        "open-restore-tool" => {
            send_reply(&proxy, id, system::open_restore_tool());
            return;
        }
        "get-visual-effects" => {
            send_reply(&proxy, id, system::get_visual_effects());
            return;
        }
        _ => {}
    }

    std::thread::spawn(move || match cmd.as_str() {
        "check-update" => {
            let info = serde_json::to_value(updater::check_update()).unwrap_or_else(|_| json!({}));
            send_reply(&proxy, id, info);
        }
        "apply-update" => {
            let asset_url = payload["assetUrl"].as_str().unwrap_or("");
            let asset_name = payload["assetName"].as_str();
            let p_prog = proxy.clone();
            let res = updater::download_and_apply_update(asset_url, asset_name, move |pct, stage| {
                emit_event(
                    &p_prog,
                    "update-progress",
                    json!({ "pct": pct, "stage": stage }),
                );
            });
            match res {
                Ok(()) => {
                    send_reply(&proxy, id, json!({ "ok": true }));
                    std::thread::sleep(Duration::from_millis(250));
                    let _ = proxy.send_event(AppEvent::ExitApp);
                }
                Err(e) => {
                    send_reply(&proxy, id, json!({ "ok": false, "error": e }));
                }
            }
        }
        "detect-gpu" => {
            send_reply(&proxy, id, system::detect_gpu());
        }
        "check-packages-status" => {
            send_reply(&proxy, id, installers::check_packages_status());
        }
        "get-power-plan" => {
            send_reply(&proxy, id, system::get_power_plan());
        }
        "set-power-plan" => {
            let mode = payload.as_str().unwrap_or("balanced");
            let p_clone = proxy.clone();
            let res = system::set_power_plan(mode, |msg_text, kind| {
                emit_event(
                    &p_clone,
                    "task-progress",
                    build_log_event(json!({ "task": "powerplan", "type": kind }), msg_text),
                );
            });
            send_reply(&proxy, id, res);
        }
        "set-visual-effects" => {
            let mode = payload.as_str().unwrap_or("default");
            let p_clone = proxy.clone();
            let res = system::set_visual_effects(mode, |msg_text, kind| {
                emit_event(
                    &p_clone,
                    "task-progress",
                    build_log_event(json!({ "task": "visual", "type": kind }), msg_text),
                );
            });
            send_reply(&proxy, id, res);
        }
        "clean-temp-files" => {
            let p_clone = proxy.clone();
            let res = system::clean_temp_files(|msg_text, kind| {
                emit_event(
                    &p_clone,
                    "task-progress",
                    build_log_event(json!({ "task": "cleantemp", "type": kind }), msg_text),
                );
            });
            send_reply(&proxy, id, res);
        }
        "create-restore-point" => {
            let desc = payload.as_str();
            let p_clone = proxy.clone();
            let res = system::create_restore_point(desc, |msg_text, kind| {
                emit_event(
                    &p_clone,
                    "backup-progress",
                    build_log_event(json!({ "type": kind }), msg_text),
                );
            });
            send_reply(&proxy, id, res);
        }
        "run-task" => {
            let task = payload.as_str().unwrap_or("");
            let p_clone = proxy.clone();
            let res = system::run_task(task, |msg_text, kind| {
                emit_event(
                    &p_clone,
                    "task-progress",
                    build_log_event(json!({ "task": task, "type": kind }), msg_text),
                );
            });
            send_reply(&proxy, id, res);
        }
        "install-package" => {
            let pkg = payload.as_str().unwrap_or("").to_string();
            let p_msg = proxy.clone();
            let pkg_msg = pkg.clone();
            let p_pct = proxy.clone();
            let pkg_pct = pkg.clone();

            let res = installers::install_package(
                &pkg,
                move |msg_text, kind, progress_id| {
                    emit_event(
                        &p_msg,
                        "install-progress",
                        build_log_event(
                            json!({
                                "pkg": pkg_msg,
                                "type": kind,
                                "progressId": progress_id
                            }),
                            msg_text,
                        ),
                    );
                },
                move |pct| {
                    emit_event(
                        &p_pct,
                        "install-progress",
                        json!({
                            "pkg": pkg_pct,
                            "msg": Value::Null,
                            "type": "install-progress",
                            "installPct": pct
                        }),
                    );
                },
            );
            send_reply(&proxy, id, res);
        }
        "notify" => {
            let title = payload["title"].as_str();
            let body = payload["body"].as_str().unwrap_or("");
            let _ = system::notify(title, body);
            send_reply(&proxy, id, json!({ "ok": true }));
        }
        _ => {
            send_error(&proxy, id, &format!("Comando desconhecido: {cmd}"));
        }
    });
}
