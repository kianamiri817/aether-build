import path from "path"
import tailwindcss from "@tailwindcss/vite"
import react from "@vitejs/plugin-react"
import { defineConfig } from "vite"

// https://vite.dev/config/
// Tauri-recommended dev-server settings: fixed port matching tauri.conf.json's
// devUrl, no screen-clearing (so Rust build errors stay visible), and ignore
// src-tauri/ in the watcher since Cargo has its own rebuild loop.
export default defineConfig({
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: {
      "@": path.resolve(__dirname, "./src"),
      // Mock Tauri APIs when running outside Tauri (plain browser)
      "@tauri-apps/api/core": path.resolve(__dirname, "./src/lib/tauri-mock.ts"),
      "@tauri-apps/api/event": path.resolve(__dirname, "./src/lib/tauri-mock.ts"),
      "@tauri-apps/api/window": path.resolve(__dirname, "./src/lib/tauri-mock.ts"),
    },
  },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
})
