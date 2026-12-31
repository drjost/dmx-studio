/// <reference types="vite/client" />
// One colour per meaning, each from one CSS variable (US-831).
import { flushSync, mount, unmount } from "svelte";
import { describe, expect, it } from "vitest";
import MessageBar from "../src/components/MessageBar.svelte";
import { channelSource, SOURCE_COLOURS as CHANNEL_COLOURS } from "../src/lib/channelsboard";
import { kindColour } from "../src/lib/flowboard";
import { GROUP_COLOURS } from "../src/lib/groupcolours";
import { CHIP_COLOURS } from "../src/lib/linking";
import { chipLook } from "../src/lib/livecard";
import { messages, states } from "../src/lib/messages.svelte";
import { colourOf, COLOURS } from "../src/lib/pages";
import type { ChannelsReport } from "../src/protocol/ChannelsReport";
import type { Link } from "../src/protocol/Link";
import type { State } from "../src/protocol/State";
import { must } from "./fixtures/dom";
import { show } from "./fixtures/show";

const sources = import.meta.glob("../src/**/*.{svelte,ts,css}", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;
const tokens = sources["../src/app.css"] ?? "";
const to = (link: Link) =>
  colourOf({ name: "", kind: "Button", x: 1, y: 1, w: 1, h: 1, targets: [link] });

describe("one colour per meaning", () => {
  // @req US-831, FR-1482
  it("has a variable for every meaning", () => {
    for (const name of [
      "--warn-ink",
      "--blackout",
      "--blackout-on",
      "--kind-scene",
      "--kind-control",
      "--kind-effect",
      "--kind-hand",
      "--kind-processing",
      "--kind-group-channel",
      "--kind-palette",
      "--control-amber",
      "--control-grey",
      "--attr-red",
      "--attr-intensity",
      "--group-1",
      "--group-12",
      "--dim-disabled",
      "--dim-muted",
    ])
      expect(tokens, name).toMatch(new RegExp(`${name}:`));
    expect(COLOURS.Amber).toBe("var(--control-amber)");
    expect(GROUP_COLOURS[0]).toBe("var(--group-1)");
  });

  // @req US-831, FR-1483
  it("colours the source kinds as the Signal flow legend does, everywhere", () => {
    expect(kindColour("Effect")).toBe("var(--kind-effect)");
    expect(kindColour("ByHand")).toBe("var(--kind-hand)");
    expect(CHANNEL_COLOURS).toMatchObject({
      scene: "var(--kind-scene)",
      control: "var(--kind-control)",
      effect: "var(--kind-effect)",
      hand: "var(--kind-hand)",
      group: "var(--kind-group-channel)",
    });
    const report = {
      sources: [{ address: 1, kind: "Control", name: "Fader 1", group: null }],
    } as unknown as ChannelsReport;
    const fader = { attribute: "Red", name: null, addresses: [1], max: 255, fixtures: [1] };
    expect(channelSource(report, fader as never, false)).toEqual({
      text: "Fader 1",
      kind: "control",
    });
    expect(to({ type: "Effect", name: "Chase" })).toBe("var(--kind-effect)");
    expect(to({ type: "Group", name: "Front" })).toBe("var(--kind-group-channel)");
    expect(to({ type: "Fixture", fixture: 1 })).toBe("var(--kind-group-channel)");
    expect(CHIP_COLOURS.Effect).toBe("var(--kind-effect)");
    expect(chipLook("Effects").colour).toBe("var(--kind-effect)");
  });

  // @req US-831, FR-1484
  it("shows Locate in attention", () => {
    expect(sources["../src/Locate.svelte"]).toContain("var(--warn-bg)");
    expect(sources["../src/lib/flowboard.ts"]).toMatch(/"Locate"[^}]*var\(--warn\)/);
  });

  const quiet = (patch: Partial<State>) => show({ fixtures: [], universes: [], ...patch });

  // @req US-831, FR-1482, FR-1484
  it.each([
    ["a lost connection", () => states(quiet({}), "outdated"), "--danger"],
    ["output off", () => states(quiet({ output_enabled: false })), "--danger"],
    ["an error", undefined, "--danger"],
    ["Blackout", () => states(quiet({ blackout: true })), "--blackout"],
    ["Freeze", () => states(quiet({ frozen: true })), "--accent-bright"],
    ["a warning", () => states(quiet({ flashing_effects: ["Strobe"] })), "--warn-text"],
  ] as const)("colours the symbol of %s in the message bar", async (_, found, name) => {
    const names = ["--danger", "--blackout", "--accent-bright", "--warn-text"];
    const root = document.documentElement;
    names.forEach((n, i) => root.style.setProperty(n, `rgb(${i + 1}, 2, 3)`));
    const expected = `rgb(${names.indexOf(name) + 1}, 2, 3)`;
    messages.reset();
    const bar = mount(MessageBar, { target: document.body, props: { layout: "wide" } });
    if (found) messages.setStates(found());
    else messages.error("Refused");
    flushSync();
    const colour = (selector: string) =>
      getComputedStyle(must(document.querySelector(`${selector} .symbol`))).color;
    expect(colour(".msgbar .message")).toBe(expected);
    if (found) {
      messages.press();
      flushSync();
      expect(colour(".msgbar > button.sign")).toBe(expected);
    }
    await unmount(bar);
    messages.reset();
    root.removeAttribute("style");
    document.body.innerHTML = "";
  });

  // @req US-831, NFR-120
  it("holds no colour literal outside app.css", () => {
    const literal =
      /(?<![\w&])#(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{3,4})\b|\b(?:rgba?|hsla?)\(\s*[0-9.]/g;
    const found = Object.entries(sources)
      .filter(([file]) => !file.endsWith("/app.css") && !file.includes("/protocol/"))
      .flatMap(([file, code]) => (code.match(literal) ?? []).map((m) => `${file}: ${m}`));
    expect(found).toEqual([]);
  });
});
