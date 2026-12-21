import js from "@eslint/js";
import globals from "globals";

export default [
  { ignores: ["coverage/**", "node_modules/**", "tools/**", "profiles/**", "docs/**"] },
  js.configs.recommended,
  {
    files: ["src/**/*.js", "tests/**/*.js", "*.config.js"],
    languageOptions: { globals: { ...globals.browser, ...globals.node } },
  },
];
