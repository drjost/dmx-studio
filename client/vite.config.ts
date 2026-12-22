import { defineConfig } from "vite";
import { svelte } from "@sveltejs/vite-plugin-svelte";

// `npm run dev` serves the client and forwards /ws to a server on port 8080.
export default defineConfig({
  plugins: [svelte()],
  server: { proxy: { "/ws": { target: "ws://localhost:8080", ws: true } } },
});
