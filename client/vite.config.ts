import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { bundledPackages } from "./bundled";
import listed from "./bundled-packages.json" with { type: "json" };

// `npm run dev` serves the client and forwards /ws and /api to a server on port 8080.
export default defineConfig({
  plugins: [svelte(), bundledPackages(listed)],
  server: {
    proxy: {
      "/ws": { target: "ws://localhost:8080", ws: true },
      "/api": { target: "http://localhost:8080", changeOrigin: true },
    },
  },
});
