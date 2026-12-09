import { defineConfig } from "vite";
import { resolve } from "path";

export default defineConfig({
  build: {
    outDir: "static/assets",
    emptyOutDir: false,
    rollupOptions: {
      input: {
        main: resolve(__dirname, "frontend/src/main.ts"),
        uploader: resolve(__dirname, "frontend/src/uploader.ts"),
        "tiptap-editor": resolve(__dirname, "frontend/src/tiptap-editor.ts"),
        dnd: resolve(__dirname, "frontend/src/dnd.ts"),
        charts: resolve(__dirname, "frontend/src/charts.ts"),
      },
      output: {
        entryFileNames: "[name].js",
        chunkFileNames: "chunks/[name]-[hash].js",
        assetFileNames: "[name][extname]",
      },
    },
  },
});
