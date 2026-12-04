import type { AppState } from "@excalidraw/excalidraw/types";

const style = document.head.appendChild(document.createElement("style"));
let last = "";

// Excalidraw shows a crosshair for the pencil; show a circle as wide as the
// line instead. Only overrides the crosshair, so grab/eraser cursors stay.
export function penCursor(st: AppState) {
  let css = "";
  if (st.activeTool.type === "freedraw") {
    // Line width at medium pressure is perfect-freehand's size (strokeWidth * 4.25), here in screen px.
    // shortcut: clamped to 120 px because big cursor images may be dropped; bigger only if someone draws zoomed far in.
    const d = Math.min(Math.max(st.currentItemStrokeWidth * 4.25 * st.zoom.value, 4), 120);
    const s = Math.ceil(d) + 4, c = s / 2, r = d / 2;
    // White halo under a dark ring: visible on light and dark canvases.
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${s}" height="${s}">` +
      `<circle cx="${c}" cy="${c}" r="${r}" fill="none" stroke="#fff" stroke-width="3"/>` +
      `<circle cx="${c}" cy="${c}" r="${r}" fill="none" stroke="#1e1e1e" stroke-width="1"/></svg>`;
    const h = Math.round(c);
    css = `.excalidraw canvas.interactive[style*="crosshair"] { cursor: url("data:image/svg+xml,${encodeURIComponent(svg)}") ${h} ${h}, crosshair !important; }`;
  }
  if (css !== last) style.textContent = last = css;
}
