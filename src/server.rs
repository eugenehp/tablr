//! `tablr serve`: hosts the web interface. It serves static files only.
//!
//! Every conversion runs in the browser (tablr compiled to WebAssembly), so
//! tables never leave the user's machine; there is nothing to upload to. The
//! server hands out the app itself and, read-only, files from the local TeX
//! Live installation: fallback fonts for the instant PDF and the TeX files the
//! in-browser pdfTeX asks for ("Compile with LaTeX").

use anyhow::{Context, Result};
use axum::extract::Path;
use axum::http::{HeaderMap, HeaderValue, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use clap::Parser;
use rust_embed::RustEmbed;
use serde::Serialize;
use std::net::{SocketAddr, UdpSocket};
use tablr::{draw, pdf};

#[derive(RustEmbed)]
#[folder = "web/dist"]
struct Assets;

#[derive(Parser)]
#[command(
    name = "tablr serve",
    about = "Serve the tablr web interface (static; conversions run in the browser)"
)]
struct ServeArgs {
    /// Address to bind (0.0.0.0 makes it reachable from the LAN)
    #[arg(long, default_value = "0.0.0.0")]
    host: String,
    /// Port to listen on
    #[arg(short, long, default_value_t = 8080)]
    port: u16,
}

/// The pdfTeX format built by the in-browser engine itself (see web/scripts).
const ENGINE_FORMAT: &str = "swiftlatexpdftex.fmt";

pub fn run(args: &[String]) -> Result<()> {
    let args = ServeArgs::parse_from(
        std::iter::once("tablr serve".to_string()).chain(args.iter().cloned()),
    );
    let addr: SocketAddr = format!("{}:{}", args.host, args.port)
        .parse()
        .with_context(|| format!("invalid address {}:{}", args.host, args.port))?;
    if Assets::get("index.html").is_none() {
        eprintln!(
            "tablr: warning: web UI not built into this binary (run `npm run build` in web/, then rebuild)"
        );
    }

    let app = Router::new()
        .route("/api/capabilities", get(capabilities))
        .route("/fonts/{name}", get(font))
        .route("/texlive/pdftex/pk/{dpi}/{name}", get(not_found_tex))
        .route("/texlive/pdftex/{format}/{name}", get(tex_file))
        .fallback(static_asset);

    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(async move {
            let listener = tokio::net::TcpListener::bind(addr)
                .await
                .with_context(|| format!("binding {addr}"))?;
            eprintln!(
                "tablr: serving on http://{addr} (static; files are processed in the browser)"
            );
            if addr.ip().is_unspecified()
                && let Some(ip) = lan_ip()
            {
                eprintln!("tablr: on your LAN: http://{ip}:{}", addr.port());
            }
            axum::serve(listener, app)
                .with_graceful_shutdown(shutdown_signal())
                .await?;
            Ok(())
        })
}

/// Ctrl-C or SIGTERM.
async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut term = signal(SignalKind::terminate()).expect("install SIGTERM handler");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    tokio::signal::ctrl_c().await.ok();
}

/// The address other machines would reach us on (no packet is sent).
fn lan_ip() -> Option<std::net::IpAddr> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("192.0.2.1:80").ok()?;
    Some(sock.local_addr().ok()?.ip())
}

#[derive(Serialize)]
struct Capabilities {
    version: &'static str,
    /// TeX Live is available for fallback fonts and in-browser pdfTeX.
    texlive: bool,
    /// In-browser LaTeX works: the engine is bundled and TeX Live is here.
    latex_in_browser: bool,
    /// A prebuilt engine format is bundled (else browsers build their own).
    latex_format: bool,
    /// Changes whenever the engine's format (and so its TeX files) changes;
    /// the page drops its cached LaTeX files when it does.
    latex_assets_version: String,
}

async fn capabilities() -> Json<Capabilities> {
    // Whether TeX Live is here, and a version for the browser's LaTeX cache:
    // TeX Live's latex.ltx plus the bundled engine (and format, if any).
    static INFO: std::sync::OnceLock<(bool, String)> = std::sync::OnceLock::new();
    let (texlive, version) = match INFO.get() {
        Some(info) => info.clone(),
        None => {
            let info = tokio::task::spawn_blocking(|| {
                let latex = pdf::tex_file("latex.ltx");
                let mut parts: Vec<u8> = latex.clone().unwrap_or_default();
                for name in ["swiftlatexpdftex.wasm", "latex-worker.js", ENGINE_FORMAT] {
                    if let Some(f) = Assets::get(&format!("swiftlatex/{name}")) {
                        parts.extend(f.metadata.sha256_hash());
                    }
                }
                use std::hash::{Hash, Hasher};
                let mut h = std::collections::hash_map::DefaultHasher::new();
                parts.hash(&mut h);
                (latex.is_some(), format!("{:016x}", h.finish()))
            })
            .await
            .unwrap_or((false, String::new()));
            INFO.get_or_init(|| info).clone()
        }
    };
    let engine = Assets::get("swiftlatex/swiftlatexpdftex.wasm").is_some();
    Json(Capabilities {
        version: env!("CARGO_PKG_VERSION"),
        texlive,
        latex_in_browser: texlive && engine,
        latex_format: Assets::get(&format!("swiftlatex/{ENGINE_FORMAT}")).is_some(),
        latex_assets_version: version,
    })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn cached(body: Vec<u8>, mime: &str) -> Response {
    let mut r = (StatusCode::OK, body).into_response();
    let h = r.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_str(mime).unwrap());
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=604800"),
    );
    r
}

/// A fallback font for the instant PDF, by name from a fixed list.
async fn font(Path(name): Path<String>) -> Response {
    if !draw::FALLBACKS.contains(&name.as_str()) {
        return StatusCode::NOT_FOUND.into_response();
    }
    match tokio::task::spawn_blocking(move || pdf::tex_file(&name)).await {
        Ok(Some(data)) => cached(data, "font/sfnt"),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

/// The SwiftLaTeX engine's file protocol: 200 with a `fileid` header, or 301
/// for "no such file" (which it remembers).
async fn not_found_tex() -> Response {
    StatusCode::MOVED_PERMANENTLY.into_response()
}

async fn tex_file(Path((format, name)): Path<(String, String)>) -> Response {
    if name == "language.dat" {
        // Only US English hyphenation in the engine's format: keeps it small.
        return tex_response(
            &name,
            b"english hyphen.tex\n=usenglish\n=USenglish\n=american\n".to_vec(),
        );
    }
    if name == ENGINE_FORMAT {
        return match Assets::get(&format!("swiftlatex/{ENGINE_FORMAT}")) {
            Some(f) => tex_response(&name, f.data.into_owned()),
            None => not_found_tex().await,
        };
    }
    // Some files are asked for without their extension (\input foo, fonts).
    let ext = match format.as_str() {
        "3" => Some("tfm"),
        "26" => Some("tex"),
        _ => None,
    };
    let found = tokio::task::spawn_blocking(move || {
        pdf::tex_file(&name).map(|d| (name.clone(), d)).or_else(|| {
            let with = format!("{name}.{}", ext?);
            pdf::tex_file(&with).map(|d| (with, d))
        })
    })
    .await
    .ok()
    .flatten();
    match found {
        Some((file, data)) => tex_response(&file, data),
        None => not_found_tex().await,
    }
}

fn tex_response(file: &str, data: Vec<u8>) -> Response {
    let mut r = cached(data, "application/octet-stream");
    // The engine stores the file under this id in its in-memory file system.
    if let Ok(v) = HeaderValue::from_str(file) {
        r.headers_mut().insert("fileid", v);
    }
    r
}

async fn static_asset(uri: Uri, headers: HeaderMap) -> Response {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    let Some(file) = Assets::get(path).or_else(|| Assets::get("index.html")) else {
        return (
            StatusCode::NOT_FOUND,
            "web UI not built: run `npm install && npm run build` in web/, then rebuild tablr",
        )
            .into_response();
    };
    // Content hash as ETag: browsers revalidate cheaply (304) and never keep
    // a stale copy after an upgrade.
    let etag = format!("\"{}\"", hex(&file.metadata.sha256_hash()[..12]));
    let cache = if path.starts_with("assets/") {
        // Content-hashed names (Vite): cache for good.
        "public, max-age=31536000, immutable"
    } else if path.starts_with("swiftlatex/") {
        // The LaTeX engine (~16 MB): keep a week, then revalidate by ETag.
        "public, max-age=604800"
    } else {
        "no-cache"
    };
    if headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(',').any(|t| t.trim() == etag))
    {
        let mut r = StatusCode::NOT_MODIFIED.into_response();
        r.headers_mut()
            .insert(header::ETAG, HeaderValue::from_str(&etag).unwrap());
        r.headers_mut()
            .insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
        return r;
    }
    let mut r = (
        [(header::CONTENT_TYPE, file.metadata.mimetype().to_string())],
        file.data.into_owned(),
    )
        .into_response();
    let h = r.headers_mut();
    h.insert(header::ETAG, HeaderValue::from_str(&etag).unwrap());
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    r
}
