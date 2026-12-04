import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";

// Excalidraw ignores two-finger pinch zoom while the pencil is active in pen
// mode (only panning). On the tablet that is exactly when we want to zoom.
const penModePinchZoom: Plugin = {
  name: "pen-mode-pinch-zoom",
  transform(code, id) {
    if (!/@excalidraw\/excalidraw\/dist\/(dev|prod)\/index\.js/.test(id)) return;
    const re = /this\.state\.activeTool\.type\s*===\s*"freedraw"\s*&&\s*this\.state\.penMode\s*\?\s*1\s*:/;
    if (!re.test(code)) this.error("pinch-zoom patch: Excalidraw code changed, update the pattern");
    return code.replace(re, "");
  },
};

export default defineConfig({
  plugins: [react(), penModePinchZoom],
  // relative base so the webview loads assets from the app:// scheme
  base: "./",
  server: { port: 5173, strictPort: true },
  build: { target: "es2022" },
});