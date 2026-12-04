# Excalidraw Desktop

A desktop version of [Excalidraw](https://github.com/excalidraw/excalidraw) for Linux. It's an unofficial fork, not made or supported by the Excalidraw team. It works with mouse and keyboard like any desktop app, and adds proper support for pens and touch screens.

It's a small Rust app: a GTK4 window with a WebKitGTK 6.0 webview showing the Excalidraw React component. The built web files are embedded in the binary. It needs no server or network, and has no Electron or Chromium.

Pen and touch were tested on a **Dell Venue 10 Pro 5056** tablet (Intel Atom x5-Z8500, Wacom pen and touch screen) running **Debian 13 (trixie)** with GNOME on Wayland at 125 % scaling. Other devices and distributions should work if they have GTK 4 and WebKitGTK 6.0, but are untested.

## Why it's built this way

Measured on the test tablet with the same scripted pen stroke:

| Shell | Drawing frame rate |
|---|---|
| Tauri (GTK3 WebKit) | ~17 fps |
| GTK4 WebKit, page draws the stroke | ~22 fps |
| Obsidian + Excalidraw plugin (Chromium) | ~53 fps |
| **This app: GTK4 draws the live ink** | **~55 fps** (display rate) |

- GTK3 can't do fractional scaling. At 125 % it renders the webview at 2x and copies every frame on the CPU. Tauri is GTK3-only ([tauri#7335](https://github.com/tauri-apps/tauri/issues/7335)).
- WebKitGTK reports stylus input as a mouse (`pointerType: "mouse"`, pressure 0.5), so Excalidraw never detects the pen.

## Drawings

Drawings are `.excalidraw` files in `~/Documents/Excalidraw` by default (or `~/Excalidraw` without an XDG Documents folder). To use another folder, open the sidebar's Settings tab (gear) and tap **Change folder…**; the choice is kept in `~/.config/excalidraw-desktop/folder`. The open drawing saves itself one second after the last change, and again when the window closes. The **Files** button (top right) opens the sidebar's Files tab: tap a drawing to open it, or create, rename and delete drawings. They are standard Excalidraw files, so excalidraw.com can open them too.

## How pen and touch work (`shell/src/pen.rs`)

- Stylus events are caught from GDK before WebKit sees them, and re-sent into the page as real `pointerType: "pen"` events with pressure. Excalidraw's pen mode and pressure-sensitive strokes work.
- **Native ink:** with the pencil tool, the live stroke is drawn by GTK4 in a transparent layer over the webview (`shell/src/ink.rs`). It uses a Rust port of `perfect-freehand` 1.2.0 (`shell/src/freehand.rs`), the library and options Excalidraw uses, so it looks identical. At pen-up the whole stroke goes into Excalidraw as a normal element, and the native ink is removed once Excalidraw has painted it.
- Other tools (shapes, arrows, eraser, panning) send pen moves to the page, merged to one per screen frame.
- Two-finger pinch zooms the canvas, including while drawing with the pencil in pen mode. WebKit's own whole-page pinch zoom is switched off (`shell/src/main.rs`), and `vite.config.ts` removes the Excalidraw rule that blocks pinch zoom in pen mode.

## Text fields

- **On-screen keyboard** (`shell/src/osk.rs`): WebKitGTK 2.54.3 never asks GNOME for its on-screen keyboard, and 2.54.4 skips fields focused by scripts, which is how pen taps reach the page. The app uses its own copy of WebKit's GTK input method context that asks for the keyboard whenever a text field gets focus, and passes the keyboard's Backspace on to the page.
- **Pen in text fields** (`shell/src/pen.rs`): a pen press on the focused text field goes to WebKit unchanged, so the pen places the caret and selects text like a finger. A pen tap there also brings back a dismissed keyboard.
- **Android-style selection** (`shell/src/textsel.js`, `shell/src/textsel.rs`): hold still on text for half a second to select a word and get a Cut / Copy / Paste / Select all bar; it also appears after drag-selecting. The buttons run WebKit's own editing commands, because the page's clipboard API refuses pen taps.

## Build

```sh
npm ci
npm run build                     # frontend -> dist/
cd shell
cargo build --release             # needs webkitgtk-6.0 + gtk4 development files
cargo test --release              # freehand port vs perfect-freehand reference output
```

Development files: `webkitgtk-6.0 gtk4` on Arch, `libwebkitgtk-6.0-dev libgtk-4-dev` on Debian/Ubuntu.

The binary only needs glibc ≥ 2.35, so a build from a newer distro also runs on Debian 13 or Ubuntu 22.04+. At runtime it needs WebKitGTK 6.0 and GTK 4 (`libwebkitgtk-6.0-4 libgtk-4-1` on Debian/Ubuntu).

## Install

```sh
install -Dm755 shell/target/release/excalidraw-desktop ~/.local/bin/excalidraw-desktop
install -Dm644 shell/data/com.andrew.excalidraw-desktop.desktop ~/.local/share/applications/com.andrew.excalidraw-desktop.desktop
install -Dm644 shell/data/com.andrew.excalidraw-desktop.svg ~/.local/share/icons/hicolor/scalable/apps/com.andrew.excalidraw-desktop.svg
```

To install on another machine, copy the same three files to the same paths there.

## Known limits

- Only the pencil gets native ink. Other tools run at WebKit's own speed (~22 fps on the test tablet).
- With the pencil active, a pen tap on the toolbar may briefly show a dot.
- Touchpad pinch doesn't zoom (WebKit's pinch handling is switched off for touch screens and touchpads alike); use Ctrl + scroll.

## License

Excalidraw is MIT licensed (© Excalidraw); `perfect-freehand` is MIT (© Steve Ruiz). The icon is Excalidraw's logo, used here for a personal build only. The Excalidraw name and logo are not covered by the MIT license.
