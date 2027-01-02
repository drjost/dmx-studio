import { describe, expect, it } from "vitest";
import type { Control } from "../src/protocol/Control";
import type { FixtureState } from "../src/protocol/FixtureState";
import type { State } from "../src/protocol/State";
import { phoneGrid } from "../src/lib/controlpages";
import {
  MORE_LIST,
  PHONE_ICONS,
  buttonSub,
  cardMinHeight,
  channelRange,
  checkAddress,
  fixtureCount,
  functionColour,
  padText,
  phoneHeader,
  phoneOutputText,
  ruleWords,
} from "../src/lib/phone";
import { quickFixMessages } from "../src/lib/phonesetup";
import { MORE_ITEMS, PHONE_TABS } from "../src/lib/shell";

import masters from "../src/Masters.svelte?raw";

function fixture(id: number, name: string, address: number, channels = 5): FixtureState {
  return {
    id,
    name,
    type_name: "Flat Par 18",
    mode: "5ch",
    universe: 1,
    address,
    channels: new Array(channels).fill("Intensity"),
    levels: {},
    invert_pan: false,
    invert_tilt: false,
    swap: false,
  } as FixtureState;
}

function show(): State {
  return {
    fixtures: [fixture(1, "Front 1", 1, 8), fixture(2, "Front 2", 11, 8), fixture(3, "Back 1", 41)],
    groups: [{ name: "Front", fixtures: [1, 2] }],
    scenes: [],
    universes: [],
    layouts: [],
    located: [],
  } as unknown as State;
}

function control(kind: Control["kind"], extra: Partial<Control> = {}): Control {
  return { name: kind, kind, x: 1, y: 1, w: 1, h: 1, ...extra };
}

describe("the phone header", () => {
  // @req FR-500, FR-660
  it("shows the tab as the title and the Live page or the show beside it", () => {
    expect(phoneHeader("Live", "Band", "Club Night")).toEqual({ title: "Live", subtitle: "Band" });
    expect(phoneHeader("Channels", "Band", "Club Night")).toEqual({
      title: "Channels",
      subtitle: "Club Night",
    });
    expect(phoneHeader("Setup", "", undefined)).toEqual({ title: "Setup", subtitle: "" });
  });

  // @req FR-660
  it("names both output states", () => {
    expect(phoneOutputText(true)).toBe("Output on");
    expect(phoneOutputText(false)).toBe("Output off");
  });

  // @req FR-500, FR-511, FR-1208
  it("shows the name of a view opened from More and the show beside it", () => {
    expect(phoneHeader("More", "", "Club Night", "Signal flow")).toEqual({
      title: "Signal flow",
      subtitle: "Club Night",
    });
  });

  // @req FR-500
  it("keeps an icon for each phone route", () => {
    for (const tab of PHONE_TABS) expect(PHONE_ICONS[tab]).toMatch(/^M/);
  });
});

describe("More as a page", () => {
  // @req FR-511, FR-526
  it("lists every entry of More once, with a line of words", () => {
    expect(MORE_LIST.map((m) => m.item)).toEqual(MORE_ITEMS);
    for (const m of MORE_LIST) {
      expect(m.name).not.toBe("");
      expect(m.sub).not.toBe("");
    }
  });

  // @req FR-511
  it("names the entries as the board does", () => {
    const names = MORE_LIST.map((m) => m.name);
    expect(names).toContain("Page editor");
    expect(names).toContain("Patch from the library");
  });
});

describe("control cards", () => {
  // @req FR-504
  it("words the line under a button by what it does", () => {
    const s = show();
    expect(buttonSub(control("Button", { targets: [{ type: "Scene", name: "Verse" }] }), s)).toBe(
      "scene",
    );
    expect(
      buttonSub(
        control("Button", { targets: [{ type: "Flash", target: { Group: "Front" } as never }] }),
        s,
      ),
    ).toBe("hold to flash");
    expect(buttonSub(control("Button"), s)).toBe("No target or action");
  });

  // @req FR-504
  it("writes the position of a pad as pan and tilt", () => {
    expect(padText(55, 40)).toBe("pan 55 · tilt 40");
    expect(padText(49.6, 0.4)).toBe("pan 50 · tilt 0");
  });

  // @req FR-504, NFR-020
  it("gives a palette three cells in height so that its swatches keep 44 pixels", () => {
    const palette = control("ColourRow", { w: 2, h: 2 });
    expect(cardMinHeight(palette)).toBe(3);
    expect(cardMinHeight(control("Fader"))).toBe(2);
    const placed = phoneGrid([palette, control("Button", { x: 3, h: 2 })], cardMinHeight);
    expect(placed[0]?.h).toBe(3);
    expect(placed[1]?.h).toBe(2);
  });

  // @req FR-504
  it("keeps four columns and the page order when a palette is taller", () => {
    const placed = phoneGrid(
      [
        control("ColourRow", { w: 2, h: 2 }),
        control("Fader", { x: 3, w: 1 }),
        control("Fader", { x: 4 }),
      ],
      cardMinHeight,
    );
    expect(placed.map((c) => [c.x, c.y])).toEqual([
      [1, 1],
      [3, 1],
      [4, 1],
    ]);
  });
});

describe("channel rows", () => {
  // @req FR-331
  it("writes the range of a fixture under its name", () => {
    expect(channelRange(1, 1, 8)).toBe("U1 · 1–8");
    expect(channelRange(2, 41, 5)).toBe("U2 · 41–45");
  });

  // @req FR-335
  it("colours intensity amber and other functions by their light", () => {
    expect(functionColour("Intensity", "#f5f5f5")).toBe("var(--warn)");
    expect(functionColour("Red", "#ff3b30")).toBe("#ff3b30");
    expect(functionColour("Pan", null)).toBe("var(--muted)");
  });

  // @req FR-347, FR-375
  it("words the rule of a channel with its hint", () => {
    expect(ruleWords("Highest")).toEqual({ name: "HTP", hint: "highest value wins" });
    expect(ruleWords("Latest")).toEqual({ name: "LTP", hint: "latest change wins" });
    expect(ruleWords("OneSource").name).toBe("ONE SOURCE");
    expect(ruleWords("Nothing").hint).toBe("the channel stays at 0");
  });
});

describe("quick fix of a fixture", () => {
  // @req FR-508
  it("counts fixtures in the group header", () => {
    expect(fixtureCount(4)).toBe("4 fixtures");
    expect(fixtureCount(1)).toBe("1 fixture");
  });

  // @req FR-508
  it("shows the channels a fixture uses at a free address", () => {
    const c = checkAddress(show(), 1, 1, 21);
    expect(c.kind).toBe("ok");
    expect(c.text).toBe("Uses 21–28.");
  });

  // @req FR-508
  it("names the fixtures that share channels, and asks for a confirmation", () => {
    const c = checkAddress(show(), 1, 1, 5);
    expect(c.kind).toBe("clash");
    expect(c.clashes).toEqual(["Front 2"]);
    expect(checkAddress(show(), 1, 1, 3).kind).toBe("ok");
    expect(checkAddress(show(), 1, 2, 5).kind).toBe("ok");
    const d = checkAddress(show(), 1, 1, 10);
    expect(d.kind).toBe("clash");
    expect(d.clashes).toEqual(["Front 2"]);
    expect(d.text).toBe("Also used by Front 2. You will be asked to confirm.");
  });

  // @req FR-508
  it("refuses an address outside the universe", () => {
    expect(checkAddress(show(), 1, 1, 0).kind).toBe("bad");
    const c = checkAddress(show(), 1, 1, 510);
    expect(c.kind).toBe("bad");
    expect(c.text).toBe("Address 1 to 505 for this fixture.");
    expect(checkAddress(show(), 1, 1, Number.NaN).kind).toBe("bad");
  });

  // @req FR-508
  it("sends the confirmation with the change of address", () => {
    const fix = { name: "Front 1", universe: 1, address: 10, group: "Front" };
    const asked = quickFixMessages(show(), 1, fix);
    const confirmed = quickFixMessages(show(), 1, fix, true);
    expect(asked[0]).toMatchObject({ type: "EditFixtures", confirmed: false });
    expect(confirmed[0]).toMatchObject({ type: "EditFixtures", confirmed: true });
  });
});

describe("the masters bar of the phone", () => {
  // @req FR-503, FR-1635, FR-1470
  it("gives compact master controls their full accessible names", () => {
    expect(masters).toContain('aria-label="Blackout"');
    expect(masters).toContain('aria-label="Freeze"');
    expect(masters).toContain('aria-label="Grand master"');
  });
  // @req FR-503, FR-1482
  it("draws the phone grand master amber only while it is below 100%", () => {
    expect(masters).not.toMatch(/\.bar \.master input\s*\{[^}]*var\(--warn\)/);
    expect(masters).toMatch(/\.bar \.master\.lowered input\s*\{[^}]*accent-color:\s*var\(--warn\)/);
  });
});
