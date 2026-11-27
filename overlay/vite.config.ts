import { defineConfig } from "vite";

// Servi par psb-server sous /overlay/ ; les assets sont résolus en /overlay/assets/*.
export default defineConfig({
  base: "/overlay/",
  build: { outDir: "dist", emptyOutDir: true },
});
