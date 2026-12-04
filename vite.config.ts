import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  // relative base so the webview loads assets from the app:// scheme
  base: "./",
  server: { port: 5173, strictPort: true },
  build: { target: "es2022" },
});