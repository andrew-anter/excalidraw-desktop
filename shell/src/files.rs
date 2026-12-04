//! The drawings folder, served to the page under app://localhost/files/:
//! `GET files/` lists one "mtime_ms\tname" line per drawing;
//! `GET`, `PUT` (body = file contents) and `DELETE` on `files/<name>`.
//! `settings/folder`: `GET` returns the folder path, `POST` lets the user pick
//! a new one (saved in ~/.config/excalidraw-desktop/folder) and returns it.

use std::{
    fmt::Write as _,
    fs, io,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use gtk::{gio, glib, prelude::*};

fn config() -> PathBuf {
    glib::user_config_dir().join("excalidraw-desktop").join("folder")
}

fn dir() -> PathBuf {
    fs::read_to_string(config())
        .ok()
        .map(|s| PathBuf::from(s.trim_end_matches('\n')))
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| {
            glib::user_special_dir(glib::UserDirectory::Documents)
                .unwrap_or_else(glib::home_dir)
                .join("Excalidraw")
        })
}

/// Plain `*.excalidraw` names only: no paths, no hidden or temp files.
fn valid(name: &str) -> bool {
    name.len() > ".excalidraw".len()
        && name.ends_with(".excalidraw")
        && !name.starts_with('.')
        && !name.contains(['/', '\n', '\0'])
}

fn list(dir: &Path) -> io::Result<Vec<u8>> {
    let mut out = String::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let Some(name) = entry.file_name().to_str().filter(|n| valid(n)).map(str::to_owned) else {
            continue;
        };
        let modified = entry.metadata()?.modified()?;
        let ms = modified.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
        writeln!(out, "{ms}\t{name}").unwrap();
    }
    Ok(out.into_bytes())
}

fn respond(req: &webkit6::URISchemeRequest, name: &str) -> io::Result<Vec<u8>> {
    let dir = dir();
    fs::create_dir_all(&dir)?;
    if name.is_empty() {
        return list(&dir);
    }
    let name = glib::Uri::unescape_string(name, Some("/"))
        .filter(|n| valid(n))
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, format!("bad file name {name:?}")))?;
    let path = dir.join(name.as_str());
    match req.http_method().as_deref() {
        Some("PUT") => {
            // Write a hidden temp file and rename it over the drawing, so a
            // crash or power loss mid-save never leaves a half-written file.
            let tmp = dir.join(format!(".{name}.tmp"));
            let mut file = fs::File::create(&tmp)?;
            if let Some(body) = req.http_body() {
                io::copy(&mut body.into_read(), &mut file)?;
            }
            file.sync_all()?;
            fs::rename(&tmp, &path)?;
            Ok(Vec::new())
        }
        Some("DELETE") => fs::remove_file(&path).map(|_| Vec::new()),
        _ => fs::read(&path),
    }
}

fn reply(req: &webkit6::URISchemeRequest, result: io::Result<Vec<u8>>) {
    match result {
        Ok(body) => {
            let len = body.len() as i64;
            let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(body));
            req.finish(&stream, len, Some("application/json"));
        }
        Err(e) => req.finish_error(&mut glib::Error::new(gio::IOErrorEnum::Failed, &e.to_string())),
    }
}

pub fn handle(req: &webkit6::URISchemeRequest, name: &str) {
    reply(req, respond(req, name));
}

fn folder_path() -> Vec<u8> {
    dir().to_string_lossy().into_owned().into_bytes()
}

pub fn folder(req: &webkit6::URISchemeRequest) {
    if req.http_method().as_deref() != Some("POST") {
        return reply(req, Ok(folder_path()));
    }
    let parent = req.web_view().and_then(|wv| wv.root()).and_then(|r| r.downcast::<gtk::Window>().ok());
    let dialog = gtk::FileDialog::builder()
        .title("Folder for drawings")
        .initial_folder(&gio::File::for_path(dir()))
        .build();
    let req = req.clone();
    dialog.select_folder(parent.as_ref(), None::<&gio::Cancellable>, move |picked| {
        // Cancelled: keep the current folder.
        let saved = match picked.ok().and_then(|f| f.path()) {
            Some(path) => fs::create_dir_all(config().parent().unwrap())
                .and_then(|_| fs::write(config(), path.as_os_str().as_encoded_bytes())),
            None => Ok(()),
        };
        reply(&req, saved.map(|_| folder_path()));
    });
}
