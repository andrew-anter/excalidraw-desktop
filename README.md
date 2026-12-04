# Excalidraw Desktop

A light desktop version of [Excalidraw](https://github.com/excalidraw/excalidraw) for a Linux pen tablet (Dell Venue 10 Pro, Debian 13, GNOME on Wayland).

It's a small Rust app: a GTK4 window with a WebKitGTK 6.0 webview showing the Excalidraw React component. The built web files are embedded in the binary. It needs no server or network, and has no Electron or Chromium.

## Why it's built this way

Measured on the tablet with the same scripted pen stroke:

| Shell | Drawing frame rate |
|---|---|
| Tauri (GTK3 WebKit) | ~17 fps |
| GTK4 WebKit, page draws the stroke | ~22 fps |
| Obsidian + Excalidraw plugin (Chromium) | ~53 fps |
| **This app: GTK4 draws the live ink** | **~55 fps** (display rate) |

- GTK3 can't do fractional scaling. At 125 % it renders the webview at 2x and copies every frame on the CPU. Tauri is GTK3-only ([tauri#7335](https://github.com/tauri-apps/tauri/issues/7335)).
- WebKitGTK reports stylus input as a mouse (`pointerType: "mouse"`, pressure 0.5), so Excalidraw never detects the pen.

## How the pen works (`shell/src/pen.rs`)

- Stylus events are caught from GDK before WebKit sees them, and re-sent into the page as real `pointerType: "pen"` events with pressure. Excalidraw's pen mode and pressure-sensitive strokes work.
- **Native ink:** with the pencil tool, the live stroke is drawn by GTK4 in a transparent layer over the webview (`shell/src/ink.rs`). It uses a Rust port of `perfect-freehand` 1.2.0 (`shell/src/freehand.rs`), the library and options Excalidraw uses, so it looks identical. At pen-up the whole stroke goes into Excalidraw as a normal element, and the native ink is removed once Excalidraw has painted it.
- Other tools (shapes, arrows, eraser, panning) send pen moves to the page, merged to one per screen frame.
- Two-finger pinch zooms the canvas, including while drawing with the pencil in pen mode. WebKit's own whole-page pinch zoom is switched off (`shell/src/main.rs`), and `vite.config.ts` removes the Excalidraw rule that blocks pinch zoom in pen mode.

## Build (on Arch, for the Debian 13 tablet)

```sh
npm ci
npm run build                     # frontend -> dist/
cd shell
cargo build --release             # needs webkitgtk-6.0 + gtk4 development files
cargo test --release              # freehand port vs perfect-freehand reference output
```

If `webkitgtk-6.0` isn't installed on the build machine, extract its Arch package into a folder. Point its `.pc` files there and set `PKG_CONFIG_PATH` to that folder's `usr/lib/pkgconfig`.

The binary only needs glibc ≥ 2.35, so it runs on Debian 13 (glibc 2.41). The tablet needs `libwebkitgtk-6.0-4` and `libgtk-4-1`.

## Install on the tablet

```sh
scp shell/target/release/excalidraw-desktop delltablet:.local/bin/
scp shell/data/com.andrew.excalidraw-desktop.desktop delltablet:.local/share/applications/
scp shell/data/com.andrew.excalidraw-desktop.svg delltablet:.local/share/icons/hicolor/scalable/apps/
```

## Known limits

- Drawings are not saved between runs; use Export.
- Only the pencil gets native ink. Other tools run at WebKit's ~22 fps.
- With the pencil active, a pen tap on the toolbar may briefly show a dot.

## License

Excalidraw is MIT licensed (© Excalidraw); `perfect-freehand` is MIT (© Steve Ruiz). The icon is Excalidraw's logo, used here for a personal build only. The Excalidraw name and logo are not covered by the MIT license.
