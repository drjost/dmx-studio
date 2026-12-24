import { defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    environment: "jsdom",
    include: ["tests/**/*.test.ts"],
    // Style sheets are read as text by the tests of the shared look (NFR-056).
    css: true,
    coverage: {
      provider: "v8",
      include: ["src/**/*.ts"],
      exclude: ["src/main.ts"],
      thresholds: { lines: 80 },
      reporter: ["text", "cobertura"],
    },
  },
});
