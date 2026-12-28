import { describe, expect, it } from "vitest";
import { isCovered, pickerEntries, searchEntries, toggleTarget } from "../src/lib/targetpicker";
import { at, show } from "./fixtures/show";

describe("the target picker", () => {
  // @req US-164, FR-410
  it("lists groups, fixtures and the channels of each fixture", () => {
    const entries = pickerEntries(show());
    expect(entries.filter((e) => e.section === "Groups").map((e) => e.label)).toEqual([
      "Pars",
      "Spots",
    ]);
    const par = entries.findIndex((e) => e.key === "fixture:1");
    expect(entries.slice(par, par + 5).map((e) => e.detail)).toEqual([
      "Par · U1 · 1",
      "U1 · 1",
      "U1 · 2",
      "U1 · 3",
      "U1 · 4",
    ]);
    expect(entries[par + 2]?.link).toEqual({ type: "Channel", universe: 1, channel: 2 });
  });

  // @req US-164, FR-410
  it("finds entries by name or address and keeps the fixture of a found channel", () => {
    const found = searchEntries(pickerEntries(show()), "pan");
    expect(found.map((e) => e.label)).toEqual(["Spot 1", "Spot 1 · Pan", "Spot 2", "Spot 2 · Pan"]);
  });

  // @req US-164, FR-410
  it("chooses several targets and greys the fixtures and channels a chosen target covers", () => {
    const chosen = toggleTarget(toggleTarget([], { type: "Group", name: "Spots" }), {
      type: "Fixture",
      fixture: 1,
    });
    expect(chosen).toEqual([
      { type: "Group", name: "Spots" },
      { type: "Fixture", fixture: 1 },
    ]);
    const entries = pickerEntries(show());
    const byKey = (key: string) =>
      at(
        entries.filter((e) => e.key === key),
        0,
      );
    expect(isCovered(byKey("fixture:3"), chosen, show())).toBe(true);
    expect(isCovered(byKey("channel:1.11"), chosen, show())).toBe(true);
    expect(isCovered(byKey("channel:1.2"), chosen, show())).toBe(true);
    expect(isCovered(byKey("fixture:2"), chosen, show())).toBe(false);
    expect(toggleTarget(chosen, { type: "Fixture", fixture: 1 })).toEqual([
      { type: "Group", name: "Spots" },
    ]);
  });

  // @req US-164, FR-410
  it("lists the group channels under their group, greyed when the group is chosen", () => {
    const s = show({
      group_channels: [
        {
          group: "Pars",
          offered: [],
          channels: [
            {
              name: "Warmth",
              kind: "Own",
              changed: false,
              attribute: null,
              routes: [],
              processing: { limit: 100, curve: "Linear", strength: 0, smoothing_ms: 0 },
            },
          ],
        },
      ],
    } as never);
    const entries = pickerEntries(s);
    const warmth = at(
      entries.filter((e) => e.key === "groupchannel:Pars/Warmth"),
      0,
    );
    expect(warmth.link).toEqual({ type: "GroupChannel", group: "Pars", channel: "Warmth" });
    expect(isCovered(warmth, [{ type: "Group", name: "Pars" }], s)).toBe(true);
  });
});
