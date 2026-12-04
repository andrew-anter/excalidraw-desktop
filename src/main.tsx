import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { Excalidraw } from "@excalidraw/excalidraw";
import type { ExcalidrawImperativeAPI } from "@excalidraw/excalidraw/types";
import "@excalidraw/excalidraw/index.css";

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
      <Excalidraw excalidrawAPI={(api) => (window.excalidrawAPI = api)} />
    </div>
  </StrictMode>,
);