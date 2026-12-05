import { defineConfig } from "vite";
import { resolve } from "node:path";

export default defineConfig({
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: {
    target: "es2022",
    rollupOptions: {
      input: {
        island: resolve(__dirname, "index.html"),
        preview: resolve(__dirname, "preview.html"),
        settings: resolve(__dirname, "settings.html"),
      },
    },
  },
  test: { globals: true, environment: "node" },
});
