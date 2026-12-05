//! GTK4 + WebKitGTK 6.0 shell for Excalidraw.
//!
//! GTK4 rather than Tauri: Tauri/wry are GTK3-only, and GTK3 copies every
//! webview frame through the CPU at 2x size on fractionally scaled screens —
//! ~17 fps while drawing on the tablet.

mod files;
mod freehand;
mod ink;
mod osk;
mod pen;
mod textsel;

use gtk::{gio, glib, prelude::*};
use include_dir::{include_dir, Dir};
use webkit6::prelude::*;

static DIST: Dir = include_dir!("$CARGO_MANIFEST_DIR/../dist");

fn mime(path: &str) -> &'static str {
    match path.rsplit('.').next() {
        Some("html") => "text/html",
        Some("js" | "mjs") => "text/javascript",
        Some("css") => "text/css",
        Some("json") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("woff2") => "font/woff2",
        Some("wasm") => "application/wasm",
        _ => "application/octet-stream",
    }
}

/// Serve the embedded `dist/` build under app://localhost/.
fn serve(req: &webkit6::URISchemeRequest) {
    let path = req.path().unwrap_or_default();
    let path = match path.trim_start_matches('/') {
        "" => "index.html",
        p => p,
    };
    if let Some(name) = path.strip_prefix("files/") {
        return files::handle(req, name);
    }
    if path == "settings/folder" {
        return files::folder(req);
    }
    match DIST.get_file(path) {
        Some(f) => {
            let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_static(f.contents()));
            req.finish(&stream, f.contents().len() as i64, Some(mime(path)));
        }
        None => req.finish_error(&mut glib::Error::new(gio::IOErrorEnum::NotFound, path)),
    }
}

fn main() -> glib::ExitCode {
    let app = gtk::Application::new(Some("com.andrew.excalidraw-desktop"), Default::default());
    // `--kiosk`: fullscreen, no title bar. GTK rejects unknown options, so it is read here.
    let kiosk = std::env::args().skip(1).any(|a| a == "--kiosk");
    app.connect_activate(move |app| {
        let ctx = webkit6::WebContext::default().expect("no default WebContext");
        ctx.register_uri_scheme("app", serve);
        if let Some(sec) = ctx.security_manager() {
            sec.register_uri_scheme_as_secure("app");
            sec.register_uri_scheme_as_cors_enabled("app");
        }
        let wv = webkit6::WebView::builder().web_context(&ctx).build();
        // WebKit turns two-finger pinches into whole-page magnification (like
        // Ctrl +) unless the page cancels touch events, which Excalidraw doesn't.
        // Mute WebKit's pinch so Excalidraw zooms the canvas from the touches itself.
        for c in wv.observe_controllers().iter::<glib::Object>().flatten() {
            if let Ok(z) = c.downcast::<gtk::GestureZoom>() {
                z.set_propagation_phase(gtk::PropagationPhase::None);
            }
        }
        wv.set_input_method_context(Some(&osk::OskContext::new(&wv)));
        let ink = ink::InkView::new();
        pen::install(&wv, &ink);
        textsel::install(&wv);
        let overlay = gtk::Overlay::builder().child(&wv).build();
        overlay.add_overlay(&ink);
        wv.load_uri("app://localhost/");
        let window = gtk::ApplicationWindow::builder()
            .application(app)
            .title("Excalidraw Desktop")
            .default_width(1280)
            .default_height(800)
            .maximized(true)
            .child(&overlay)
            .build();
        // Save pending edits before closing. If that save fails, the window
        // stays open (the page shows the error) until the user closes it again.
        let flushed = std::cell::Cell::new(false);
        window.connect_close_request(move |w| {
            if flushed.replace(true) {
                return glib::Propagation::Proceed;
            }
            let w = w.clone();
            wv.call_async_javascript_function(
                "await window.flushSave?.()",
                None,
                None,
                None,
                None::<&gio::Cancellable>,
                move |r| {
                    if r.is_ok() {
                        w.close();
                    }
                },
            );
            glib::Propagation::Stop
        });
        if kiosk {
            window.fullscreen();
        }
        window.present();
    });
    app.run_with_args(&[] as &[&str])
}
