// Settings > Fallback Wi-Fi shows the password of this device (US-711).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import Settings from "../src/Settings.svelte";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import { show } from "./fixtures/show";

let view: object | undefined;

afterEach(() => {
  if (view) void unmount(view);
  view = undefined;
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

const settled = async () => {
  await new Promise((done) => setTimeout(done, 0));
  flushSync();
};

async function wifi(password: string | null, sent: ClientMessage[] = [], available = true) {
  const fetcher = vi.fn(() => Promise.resolve(Response.json({ password, available })));
  vi.stubGlobal("fetch", fetcher);
  view = mount(Settings, {
    target: document.body,
    props: { show: show({}), send: (m: ClientMessage) => sent.push(m), part: "wifi" },
  });
  await settled();
  return fetcher;
}

const text = () => document.body.textContent.replace(/\s+/g, " ");

describe("Settings > Fallback Wi-Fi", () => {
  // @req US-711, FR-1319
  it("shows the current password of this device and no shared default", async () => {
    const shown = "aaaa-bbbb-cccc";
    const fetcher = await wifi(shown);

    expect(fetcher).toHaveBeenCalledWith("/api/hotspot");
    expect(text()).toContain(`Password: ${shown}`);
    expect(text()).not.toContain('password is "dmx-studio"');
  });

  // @req FR-1319
  it("says so when this server has no password yet", async () => {
    await wifi(null);

    expect(text()).toContain("has no hotspot password yet");
  });

  // @req US-711, FR-1319
  it("reads the password again after it was changed", async () => {
    vi.useFakeTimers();
    const sent: ClientMessage[] = [];
    const answers = ["old-password", "venue-2027"];
    const fetcher = vi.fn(() => Promise.resolve(Response.json({ password: answers.shift() })));
    vi.stubGlobal("fetch", fetcher);
    view = mount(Settings, {
      target: document.body,
      props: { show: show({}), send: (m: ClientMessage) => sent.push(m), part: "wifi" },
    });
    await vi.runAllTimersAsync();

    const input = document.querySelector("input[type=password]") as HTMLInputElement;
    input.value = "venue-2027";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    input.form?.dispatchEvent(new Event("submit", { bubbles: true, cancelable: true }));
    await vi.runAllTimersAsync();
    flushSync();
    vi.useRealTimers();

    expect(sent).toEqual([{ type: "SetHotspotPassword", password: "venue-2027" }]);
    expect(text()).toContain("Password: venue-2027");
  });

  // @req US-880, FR-1578
  it("says that the fallback Wi-Fi is not available on this computer, without an error", async () => {
    await wifi("aaaa-bbbb-cccc", [], false);

    expect(text()).toContain("The fallback Wi-Fi is not available on this computer.");
    expect(text()).not.toContain("Raspberry Pi");
    expect(text()).toContain("Password: aaaa-bbbb-cccc");
    expect(document.querySelector("input[type=password]")).not.toBeNull();
    expect(document.querySelector("[role=alert], .error")).toBeNull();
  });
});
