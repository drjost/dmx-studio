import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vitest/config";

export default defineConfig({
  // Renders components to text, in test files of the node environment.
  plugins: [svelte()],
  // Components can be mounted in the DOM: the browser build of Svelte.
  resolve: { conditions: ["browser"] },
  test: {
    environment: "jsdom",
    include: ["tests/**/*.test.ts"],
    // Style sheets are read as text by the tests of the shared look (NFR-056).
    css: true,
    // Worktrees share node_modules by a link; a module cache that another
    // checkout filled makes Vite refuse `?raw` imports ("Denied ID").
    fsModuleCache: false,
    coverage: {
      provider: "v8",
      include: ["src/**/*.ts"],
      exclude: ["src/main.ts"],
      thresholds: { lines: 80 },
      reporter: ["text", "cobertura"],
    },
  },
});
