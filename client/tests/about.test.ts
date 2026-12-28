// Settings > About: version, licence and third-party notices (US-709).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import About from "../src/screens/settings/About.svelte";
import { packageOf } from "../bundled";
import bundledRaw from "../bundled-packages.json?raw";

let view: object | undefined;

afterEach(() => {
  if (view) void unmount(view);
  view = undefined;
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

async function about(answer: () => Promise<Response>) {
  const fetcher = vi.fn(answer);
  vi.stubGlobal("fetch", fetcher);
  view = mount(About, { target: document.body });
  await new Promise((done) => setTimeout(done, 0));
  flushSync();
  return fetcher;
}

describe("Settings > About", () => {
  // @req US-709, FR-1309
  it("shows the version, the licence and the notices of the server itself", async () => {
    const fetcher = await about(() =>
      Promise.resolve(Response.json({ version: "1.2.3", notices: "axum 0.8.9 - MIT" })),
    );

    expect(fetcher).toHaveBeenCalledWith("/api/about");
    expect(document.body.textContent).toContain("dmx-studio 1.2.3");
    expect(document.body.textContent).toContain("MIT, copyright drjost");
    expect(document.querySelector("pre")?.textContent).toBe("axum 0.8.9 - MIT");
  });

  // @req FR-1309
  it("says so when the notices cannot be read", async () => {
    await about(() => Promise.reject(new Error("gone")));

    expect(document.body.textContent).toContain("MIT, copyright drjost");
    expect(document.body.textContent).toContain("could not be loaded");
  });
});

describe("The packages of the client bundle", () => {
  // @req US-709, FR-1304, FR-1305
  it("names the package of a bundled module, so that the list stays complete", () => {
    expect(packageOf("/x/client/node_modules/svelte/src/index.js")).toBe("svelte");
    expect(packageOf("C:\\x\\node_modules\\@scope\\tool\\a.js")).toBe("@scope/tool");
    expect(packageOf("\0vite/modulepreload-polyfill.js")).toBe("vite");
    expect(packageOf("/x/client/src/App.svelte")).toBeUndefined();
    expect(JSON.parse(bundledRaw)).toContain("svelte");
  });
});
