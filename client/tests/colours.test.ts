/// <reference types="vite/client" />
// One colour per meaning, each from one CSS variable (US-831).
import { describe, expect, it } from "vitest";
import { channelSource, SOURCE_COLOURS as CHANNEL_COLOURS } from "../src/lib/channelsboard";
import { kindColour } from "../src/lib/flowboard";
import { GROUP_COLOURS } from "../src/lib/groupcolours";
import { CHIP_COLOURS } from "../src/lib/linking";
import { chipLook } from "../src/lib/livecard";
import { colourOf, COLOURS } from "../src/lib/pages";
import type { ChannelsReport } from "../src/protocol/ChannelsReport";
import type { Link } from "../src/protocol/Link";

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
  it("shows lost connection and output off in danger and Locate in attention", () => {
    const app = sources["../src/App.svelte"] ?? "";
    expect(app).toMatch(/\.notice\.outdated[\s\S]{0,120}var\(--danger/);
    expect(app).toMatch(/\.notice\.output[\s\S]{0,120}var\(--danger/);
    expect(sources["../src/Locate.svelte"]).toContain("var(--warn-bg)");
    expect(sources["../src/lib/flowboard.ts"]).toMatch(/"Locate"[^}]*var\(--warn\)/);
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
