import { flushSync, mount, unmount } from "svelte";
import { afterEach, describe, expect, it } from "vitest";
import GroupMixer from "../src/GroupMixer.svelte";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import { show } from "./fixtures/show";

let mounted: ReturnType<typeof mount> | undefined;
afterEach(async () => {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = "";
});

describe("group mixer without a group multiplier", () => {
  // @req US-888, FR-1587
  it("keeps mute, solo, group channels and their controls without a master slider", () => {
    const sent: ClientMessage[] = [];
    const state = show({
      group_channels: [
        {
          group: "Pars",
          channels: [
            {
              name: "Intensity",
              kind: "Automatic",
              changed: false,
              attribute: "Intensity",
              routes: [1, 2].map((fixture) => ({
                fixture,
                attribute: "Intensity",
                scale: 100,
                invert: false,
              })),
              processing: { limit: 100, curve: "Linear", strength: 100, smooth_ms: 0 },
            },
          ],
          offered: [],
        },
      ],
    });
    mounted = mount(GroupMixer, {
      target: document.body,
      props: { show: state, send: (m: ClientMessage) => sent.push(m) },
    });
    flushSync();
    expect(document.body.textContent).toContain("Group mixer");
    expect(document.querySelector('input[type="range"]')).toBeNull();
    expect(document.body.textContent).not.toContain("Group master");
    const mute = document.querySelector<HTMLButtonElement>('[aria-label="Mute group Pars"]');
    const solo = document.querySelector<HTMLButtonElement>('[aria-label="Solo group Pars"]');
    expect(mute).not.toBeNull();
    expect(solo).not.toBeNull();
    mute?.click();
    solo?.click();
    expect(sent).toContainEqual({
      type: "SetMute",
      target: { kind: "Group", name: "Pars" },
      on: true,
    });
    expect(sent).toContainEqual({
      type: "SetSolo",
      target: { kind: "Group", name: "Pars" },
      on: true,
    });
    const channels = [...document.querySelectorAll<HTMLButtonElement>("button")].find((b) =>
      /\b1\s+channel\b/.test(b.textContent ?? ""),
    );
    expect(channels).toBeDefined();
    channels?.click();
    flushSync();
    expect(document.querySelector('[aria-label="Group channels of Pars"]')).not.toBeNull();
    expect(document.body.textContent).toContain("Intensity");
    expect(document.body.textContent).toContain("New group channel");
    [...document.querySelectorAll<HTMLButtonElement>("button")]
      .find((button) => button.textContent?.includes("Intensity"))
      ?.click();
    flushSync();
    expect(document.body.textContent).toContain("Group fader");
    expect(document.body.textContent).toContain("Processing");
    expect(document.body.textContent).toContain("Limit");
    expect(document.body.textContent).toContain("Curve");
    expect(document.body.textContent).toContain("Smooth");
    expect(document.querySelector("table.routes")).not.toBeNull();
    expect(document.body.textContent).toContain("Back to automatic");
  });
});
