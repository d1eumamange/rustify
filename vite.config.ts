
import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { resolve } from "node:path";

const host = process.env.TAURI_DEV_HOST;

export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,

  // Следим только за frontend-файлами.
  // Cargo target и Rust workspace не должны попадать в watcher Vite.
  root: ".",

  server: {
    port: 1420,
    strictPort: true,
    host: host || false,

    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,

    watch: {
      ignored: [
        "**/target/**",
        "**/src-tauri/**",
        "**/crates/**",
        "**/node_modules/**",
        "**/.git/**",
      ],
    },
  },

  resolve: {
    alias: {
      "@": resolve(__dirname, "src"),
    },
  },
});
