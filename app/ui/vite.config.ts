import { defineConfig } from "vite";

// Servi par Tauri depuis app/ui/dist (embarqué dans l'exécutable).
export default defineConfig({
  build: { outDir: "dist", emptyOutDir: true },
});
