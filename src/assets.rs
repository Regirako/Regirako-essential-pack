use std::borrow::Cow;
use wry::http::{header::*, Request, Response, StatusCode};

pub static REGIRAKO_PNG: &[u8] = include_bytes!("../assets/regirako.png");
pub static REGIRAKO_ICON_PNG: &[u8] = include_bytes!("../assets/regirako_icon.png");

const INDEX_HTML: &[u8] = include_bytes!("../renderer/index.html");
const STYLES_CSS: &[u8] = include_bytes!("../renderer/styles.css");
const RENDERER_JS: &[u8] = include_bytes!("../renderer/renderer.js");
const I18N_JS: &[u8] = include_bytes!("../renderer/i18n.js");
const REGIRAKO_ICO: &[u8] = include_bytes!("../assets/regirako.ico");
const BACKGROUND_MP4: &[u8] = include_bytes!("../assets/background.mp4");

const GUIDE_1_1: &[u8] = include_bytes!("../assets/guide/Guide 1-1.mp4");
const GUIDE_1_2: &[u8] = include_bytes!("../assets/guide/Guide 1-2.mp4");
const GUIDE_1_3: &[u8] = include_bytes!("../assets/guide/Guide 1-3.mp4");
const GUIDE_1_4: &[u8] = include_bytes!("../assets/guide/Guide 1-4.mp4");
const GUIDE_2_1: &[u8] = include_bytes!("../assets/guide/Guide 2-1.mp4");
const GUIDE_2_2: &[u8] = include_bytes!("../assets/guide/Guide 2-2.mp4");
const GUIDE_2_3: &[u8] = include_bytes!("../assets/guide/Guide 2-3.mp4");
const GUIDE_2_4: &[u8] = include_bytes!("../assets/guide/Guide 2-4.mp4");
const GUIDE_3_1: &[u8] = include_bytes!("../assets/guide/Guide 3-1.mp4");
const GUIDE_3_2: &[u8] = include_bytes!("../assets/guide/Guide 3-2.mp4");
const GUIDE_3_3: &[u8] = include_bytes!("../assets/guide/Guide 3-3.mp4");
const GUIDE_3_4: &[u8] = include_bytes!("../assets/guide/Guide 3-4.mp4");
const GUIDE_4_1: &[u8] = include_bytes!("../assets/guide/Guide 4-1.mp4");
const GUIDE_4_2: &[u8] = include_bytes!("../assets/guide/Guide 4-2.mp4");
const GUIDE_4_3: &[u8] = include_bytes!("../assets/guide/Guide 4-3.mp4");
const GUIDE_4_4: &[u8] = include_bytes!("../assets/guide/Guide 4-4.mp4");

/// Percent-decodes URL path segments without extra dependencies.
fn decode_uri_path(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn lookup_embedded_asset(path: &str) -> Option<(&'static [u8], &'static str)> {
    let clean = decode_uri_path(path);
    let rel = clean.trim_start_matches('/');
    match rel {
        "" | "index.html" | "renderer/index.html" => {
            Some((INDEX_HTML, "text/html; charset=utf-8"))
        }
        "styles.css" | "renderer/styles.css" => Some((STYLES_CSS, "text/css; charset=utf-8")),
        "renderer.js" | "renderer/renderer.js" => {
            Some((RENDERER_JS, "application/javascript; charset=utf-8"))
        }
        "i18n.js" | "renderer/i18n.js" => {
            Some((I18N_JS, "application/javascript; charset=utf-8"))
        }
        "assets/regirako.png" => Some((REGIRAKO_PNG, "image/png")),
        "assets/regirako.ico" => Some((REGIRAKO_ICO, "image/x-icon")),
        "assets/background.mp4" => Some((BACKGROUND_MP4, "video/mp4")),
        "assets/guide/Guide 1-1.mp4" => Some((GUIDE_1_1, "video/mp4")),
        "assets/guide/Guide 1-2.mp4" => Some((GUIDE_1_2, "video/mp4")),
        "assets/guide/Guide 1-3.mp4" => Some((GUIDE_1_3, "video/mp4")),
        "assets/guide/Guide 1-4.mp4" => Some((GUIDE_1_4, "video/mp4")),
        "assets/guide/Guide 2-1.mp4" => Some((GUIDE_2_1, "video/mp4")),
        "assets/guide/Guide 2-2.mp4" => Some((GUIDE_2_2, "video/mp4")),
        "assets/guide/Guide 2-3.mp4" => Some((GUIDE_2_3, "video/mp4")),
        "assets/guide/Guide 2-4.mp4" => Some((GUIDE_2_4, "video/mp4")),
        "assets/guide/Guide 3-1.mp4" => Some((GUIDE_3_1, "video/mp4")),
        "assets/guide/Guide 3-2.mp4" => Some((GUIDE_3_2, "video/mp4")),
        "assets/guide/Guide 3-3.mp4" => Some((GUIDE_3_3, "video/mp4")),
        "assets/guide/Guide 3-4.mp4" => Some((GUIDE_3_4, "video/mp4")),
        "assets/guide/Guide 4-1.mp4" => Some((GUIDE_4_1, "video/mp4")),
        "assets/guide/Guide 4-2.mp4" => Some((GUIDE_4_2, "video/mp4")),
        "assets/guide/Guide 4-3.mp4" => Some((GUIDE_4_3, "video/mp4")),
        "assets/guide/Guide 4-4.mp4" => Some((GUIDE_4_4, "video/mp4")),
        _ => None,
    }
}

/// Serves embedded assets with zero-copy HTTP 206 Range support for WebView2 <video> elements.
pub fn serve_asset_request(request: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let Some((data, mime)) = lookup_embedded_asset(request.uri().path()) else {
        return Response::builder()
            .status(StatusCode::NOT_FOUND)
            .header(CONTENT_TYPE, "text/plain; charset=utf-8")
            .body(Cow::Borrowed(b"Not Found" as &[u8]))
            .unwrap();
    };

    let len = data.len() as u64;

    if let Some(range_hdr) = request.headers().get("range").and_then(|h| h.to_str().ok()) {
        if let Some(spec) = range_hdr.strip_prefix("bytes=") {
            let part = spec.split(',').next().unwrap_or("").trim();
            let mut parts = part.splitn(2, '-');
            let start_str = parts.next().unwrap_or("");
            let end_str = parts.next().unwrap_or("");

            let (start, mut end) = if start_str.is_empty() {
                let suffix: u64 = end_str.parse().unwrap_or(0);
                (len.saturating_sub(suffix), len.saturating_sub(1))
            } else {
                let s: u64 = start_str.parse().unwrap_or(0);
                let e: u64 = if end_str.is_empty() {
                    len.saturating_sub(1)
                } else {
                    end_str
                        .parse()
                        .unwrap_or(len.saturating_sub(1))
                        .min(len.saturating_sub(1))
                };
                (s, e)
            };

            if len == 0 || start >= len || end < start {
                return Response::builder()
                    .status(StatusCode::RANGE_NOT_SATISFIABLE)
                    .header(CONTENT_RANGE, format!("bytes */{len}"))
                    .body(Cow::Borrowed(&[] as &[u8]))
                    .unwrap();
            }

            // Cap single range chunk to 2 MiB so video seeking stays snappy without allocating huge chunks.
            const MAX_CHUNK: u64 = 2 * 1024 * 1024;
            end = end.min(start + MAX_CHUNK - 1);
            let slice = &data[start as usize..=end as usize];

            return Response::builder()
                .status(StatusCode::PARTIAL_CONTENT)
                .header(CONTENT_TYPE, mime)
                .header(ACCEPT_RANGES, "bytes")
                .header(CONTENT_RANGE, format!("bytes {start}-{end}/{len}"))
                .header(CONTENT_LENGTH, slice.len().to_string())
                .body(Cow::Borrowed(slice))
                .unwrap();
        }
    }

    Response::builder()
        .status(StatusCode::OK)
        .header(CONTENT_TYPE, mime)
        .header(ACCEPT_RANGES, "bytes")
        .header(CONTENT_LENGTH, len.to_string())
        .body(Cow::Borrowed(data))
        .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_all_ui_and_guide_assets() {
        assert!(lookup_embedded_asset("/renderer/index.html").is_some());
        assert!(lookup_embedded_asset("/renderer/styles.css").is_some());
        assert!(lookup_embedded_asset("/renderer/renderer.js").is_some());
        assert!(lookup_embedded_asset("/renderer/i18n.js").is_some());
        assert!(lookup_embedded_asset("/assets/background.mp4").is_some());
        for step in 1..=4 {
            for lang in 1..=4 {
                let p = format!("/assets/guide/Guide%20{step}-{lang}.mp4");
                assert!(lookup_embedded_asset(&p).is_some(), "missing {p}");
            }
        }
    }

    #[test]
    fn serves_partial_range_for_video() {
        let req = Request::builder()
            .uri("https://regirako.localhost/assets/background.mp4")
            .header("range", "bytes=0-1023")
            .body(Vec::new())
            .unwrap();
        let resp = serve_asset_request(&req);
        assert_eq!(resp.status(), StatusCode::PARTIAL_CONTENT);
        assert_eq!(resp.body().len(), 1024);
    }
}
