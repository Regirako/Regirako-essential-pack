#![windows_subsystem = "windows"]

mod assets;
mod installers;
mod ipc;
mod system;
mod updater;

use ipc::AppEvent;
use std::io::Cursor;
use std::path::PathBuf;
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::{Icon, WindowBuilder},
};
use wry::{WebContext, WebViewBuilder, WebViewBuilderExtWindows};

fn load_window_icon() -> Option<Icon> {
    let mut decoder = png::Decoder::new(Cursor::new(assets::REGIRAKO_ICON_PNG));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let data = &buf[..info.buffer_size()];
    match info.color_type {
        png::ColorType::Rgba => Icon::from_rgba(data.to_vec(), info.width, info.height).ok(),
        png::ColorType::Rgb => {
            let mut rgba = Vec::with_capacity((info.width * info.height * 4) as usize);
            let (chunks, _) = data.as_chunks::<3>();
            for chunk in chunks {
                rgba.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
            Icon::from_rgba(rgba, info.width, info.height).ok()
        }
        _ => None,
    }
}

fn webview_data_dir() -> PathBuf {
    // Store WebView2 profile outside /portable so portable folder stays clean.
    if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
        if !local_app_data.trim().is_empty() {
            return PathBuf::from(local_app_data)
                .join("Regirako - Essential Pack")
                .join("WebView2");
        }
    }
    std::env::temp_dir().join("regirako_webview2")
}

fn main() {
    if !system::is_admin() {
        system::show_admin_warning_dialog();
    }

    let event_loop = EventLoopBuilder::<AppEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let mut win_builder = WindowBuilder::new()
        .with_title("Regirako: Essential Pack")
        .with_inner_size(LogicalSize::new(1200.0, 790.0))
        .with_min_inner_size(LogicalSize::new(1020.0, 680.0))
        .with_background_color((16, 18, 21, 255));

    if let Some(icon) = load_window_icon() {
        win_builder = win_builder.with_window_icon(Some(icon));
    }

    let window = win_builder
        .build(&event_loop)
        .expect("Falha ao criar janela");

    let mut web_context = WebContext::new(Some(webview_data_dir()));
    let ipc_proxy = proxy.clone();

    let webview = WebViewBuilder::new_with_web_context(&mut web_context)
        .with_background_color((16, 18, 21, 255))
        .with_devtools(cfg!(debug_assertions))
        .with_https_scheme(true)
        .with_initialization_script(ipc::INIT_SCRIPT)
        .with_custom_protocol("regirako".into(), |_id, request| {
            assets::serve_asset_request(&request)
        })
        .with_ipc_handler(move |req| {
            ipc::handle_ipc_message(req.body(), ipc_proxy.clone());
        })
        .with_url("https://regirako.localhost/renderer/index.html")
        .build(&window)
        .expect("Falha ao inicializar WebView2");

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::UserEvent(AppEvent::IpcResponse {
                id,
                ok,
                payload_json,
            }) => {
                let safe_json = payload_json
                    .replace('\u{2028}', r"\u2028")
                    .replace('\u{2029}', r"\u2029");
                let js = format!("window.__rustReply({id}, {ok}, {safe_json});");
                let _ = webview.evaluate_script(&js);
            }
            Event::UserEvent(AppEvent::EmitEvent {
                channel,
                payload_json,
            }) => {
                let safe_json = payload_json
                    .replace('\u{2028}', r"\u2028")
                    .replace('\u{2029}', r"\u2029");
                let js = format!("window.__rustEmit({channel:?}, {safe_json});");
                let _ = webview.evaluate_script(&js);
            }
            Event::UserEvent(AppEvent::ExitApp) => {
                *control_flow = ControlFlow::Exit;
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                *control_flow = ControlFlow::Exit;
            }
            _ => {}
        }
    });
}
