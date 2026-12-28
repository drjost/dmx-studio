// The npm packages whose code is in the client bundle (ADR-0139). The build
// fails when the bundle holds code of a package that `bundled-packages.json`
// does not name, so that THIRD_PARTY_LICENSES.txt stays complete.
import type { Plugin } from "vite";

/** The package a bundled module comes from; none for the client's own files. */
export function packageOf(id: string): string | undefined {
  // Code the build tool adds by itself, e.g. "\0vite/modulepreload-polyfill".
  const virtual = /^\0(vite|rolldown)\//.exec(id);
  if (virtual) return virtual[1];
  const path = id.replaceAll("\\", "/");
  return /.*\/node_modules\/((?:@[^/]+\/)?[^/]+)\//.exec(path)?.[1];
}

/** Fails the build when the bundle holds code of a package that is not listed. */
export function bundledPackages(listed: string[]): Plugin {
  return {
    name: "bundled-packages",
    apply: "build",
    generateBundle(_options, bundle) {
      const found = new Set<string>();
      for (const file of Object.values(bundle)) {
        if (file.type !== "chunk") continue;
        for (const id of file.moduleIds) {
          const name = packageOf(id);
          if (name !== undefined) found.add(name);
        }
      }
      const missing = [...found].filter((name) => !listed.includes(name)).sort();
      if (missing.length > 0) {
        this.error(
          `add ${missing.join(", ")} to client/bundled-packages.json and run ` +
            "`python tools/third_party_licences.py`",
        );
      }
    },
  };
}
