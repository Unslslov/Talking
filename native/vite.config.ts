import { defineConfig } from "vite";
export default defineConfig({
  build: {
    rollupOptions: {
      input: {
        main: "index.html",
        overlay: "overlay.html",
        hints: "hints.html",
        agents: "agents.html",
      },
    },
  },
});
