import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { Excalidraw } from "@excalidraw/excalidraw";
import type { ExcalidrawImperativeAPI } from "@excalidraw/excalidraw/types";
import "@excalidraw/excalidraw/index.css";
import { FilesSidebar, FilesTrigger, init, onChange } from "./files";
import { penCursor } from "./cursor";

// WebKitGTK turns one-finger drags into wheel events (so Excalidraw pans) unless
// the page cancels the touches. Pointer events still reach Excalidraw.
for (const type of ["touchstart", "touchmove"] as const) {
  document.addEventListener(type, (e) => (e.target as Element).matches?.("canvas.interactive") && e.preventDefault(), { passive: false });
}

// The native pen bridge (shell/src/pen.rs) reads the active tool, zoom and
// stroke style from here to draw live ink exactly like Excalidraw does.
declare global {
  interface Window {
    excalidrawAPI?: ExcalidrawImperativeAPI;
  }
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <div style={{ height: "100%" }}>
      <Excalidraw
        excalidrawAPI={(api) => {
          window.excalidrawAPI = api;
          init(api);
        }}
        onChange={(_elements, appState) => {
          onChange();
          penCursor(appState);
        }}
        // The Files tab replaces Open and Save; Export still saves a copy elsewhere.
        UIOptions={{ canvasActions: { loadScene: false, saveToActiveFile: false } }}
      >
        <FilesTrigger />
        <FilesSidebar />
      </Excalidraw>
    </div>
  </StrictMode>,
);
