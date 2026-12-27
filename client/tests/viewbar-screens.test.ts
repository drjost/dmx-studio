// The view bar of Setup, Channels and Connections, and the views without one
// (US-643).
import { flushSync, mount, tick, unmount, type Component } from "svelte";
import { render } from "svelte/server";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import ChannelsScreen from "../src/screens/ChannelsScreen.svelte";
import ConnectionsScreen from "../src/screens/ConnectionsScreen.svelte";
import ProjectsScreen from "../src/screens/ProjectsScreen.svelte";
import SettingsScreen from "../src/screens/SettingsScreen.svelte";
import SetupScreen from "../src/screens/SetupScreen.svelte";
import type { ScreenContext } from "../src/screens/context";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { State } from "../src/protocol/State";
import { forgetSearches } from "../src/lib/viewbar";
import { liveProps } from "./fixtures/props.svelte";
import { fixture, layout, show } from "./fixtures/show";
import { all, button, click, key, text } from "./fixtures/dom";

let mounted: ReturnType<typeof mount> | undefined;

beforeEach(() => {
  window.localStorage.clear();
  forgetSearches();
});
afterEach(async () => {
  await leave();
});
async function leave() {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = "";
}

/** Two groups on universe 1 and one fixture on universe 2. */
function rig(patch: Partial<State> = {}): State {
  const base = show();
  return show({
    fixtures: [...base.fixtures, { ...fixture(9, "Far wash", ["Intensity"], 1), universe: 2 }],
    groups: [
      { name: "Front", fixtures: [1, 2] },
      { name: "Movers", fixtures: [3] },
    ],
    ...patch,
  });
}

function open(screen: Component<{ ctx: ScreenContext }>, patch: Partial<ScreenContext> = {}) {
  const sent: ClientMessage[] = [];
  const opened: string[] = [];
  const props = liveProps<{ ctx: ScreenContext }>({
    ctx: {
      show: rig(),
      send: (m: ClientMessage) => sent.push(m),
      layout: "wide",
      width: 1440,
      height: 900,
      panels: "side",
      selection: [],
      select: (ids: number[]) => (props.ctx.selection = ids),
      projects: undefined,
      library: { found: undefined, manufacturers: [], opened: undefined },
      section: undefined,
      open: (view: string) => opened.push(view),
      master: { status: undefined, previous: null },
      flow: undefined,
      channels: undefined,
      effectPreview: undefined,
      nodes: undefined,
      network: { status: undefined, at: 0, unreachable: false },
      connected: true,
      ...patch,
    } as unknown as ScreenContext,
  });
  mounted = mount(screen, { target: document.body, props });
  flushSync();
  return { sent, opened, props };
}

const bar = () => document.querySelector(".viewbar") as HTMLElement;
const zones = () => all("[data-zone]", bar()).map((z) => z.getAttribute("data-zone"));
const zone = (name: string) => bar().querySelector(`[data-zone="${name}"]`) as HTMLElement;
const names = (name: string) => all("button", zone(name)).map(text);
const panel = (label: string) => {
  const found = document.querySelector<HTMLElement>(`[aria-label="${label}"]`);
  return found && !found.closest("[hidden]") ? found : null;
};
const toggle = (side: "left" | "right") => zone(side).querySelector("button") as HTMLButtonElement;
const press = (b: HTMLElement) => {
  b.click();
  flushSync();
};
const field = (label: string) =>
  document.querySelector<HTMLInputElement>(`[aria-label="${label}"]`)!;
const type = (label: string, value: string) => {
  const input = field(label);
  input.value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  flushSync();
  return input;
};
const menu = () => {
  click("More actions", bar());
  return all('[role="menuitem"]', bar()) as HTMLButtonElement[];
};

describe("the view bar of Setup", () => {
  const search = "Search fixtures or groups";
  const tree = () => document.querySelector('[aria-label="Patch by group"]') as HTMLElement;
  const groups = () => all("section", tree()).map((s) => s.getAttribute("aria-label"));

  // @req US-643, FR-1080, FR-1081, FR-1084, FR-1091
  it("holds the toggle, sub-views, search, count, actions and primary", () => {
    open(SetupScreen);
    expect(all(".viewbar")).toHaveLength(1);
    expect(document.querySelector(".centre .bar")).toBeNull();
    expect(zones()).toEqual([
      "left",
      "tabs",
      "search",
      "status",
      "actions",
      "primary",
      "menu",
      "right",
    ]);
    expect(names("tabs")).toEqual(["Fixtures", "Addresses", "Stage plan"]);
    expect(text(zone("status"))).toBe("4 fixtures · 0 selected");
    expect(names("actions")).toEqual(["Locate"]);
    expect(names("primary")).toEqual(["+ Add fixtures"]);
    expect(text(toggle("left"))).toBe("Library");
    expect(text(toggle("right"))).toBe("Properties");
  });

  // @req US-643, FR-1090, FR-1093
  it("keeps the library, the queue, the hint and the patch", () => {
    open(SetupScreen);
    const lib = panel("Library")!;
    expect(lib.textContent).toContain("Click to queue · drag to a group");
    expect(lib.textContent).toContain("To add · 0 fixtures");
    expect(lib.textContent).toContain("Add to patch");
    expect(panel("Properties")!.textContent).toContain("Select one or more fixtures");
    expect(tree().textContent).toContain("for a new group");
  });

  // @req US-643, FR-1085, FR-1091
  it("has Duplicate, Select none and Connections in the menu", () => {
    const { opened } = open(SetupScreen);
    const items = menu();
    expect(items.map(text)).toEqual(["Duplicate Ctrl+D", "Select none", "Connections"]);
    expect(items.map((i) => i.disabled)).toEqual([true, true, false]);
    press(items[2]!);
    expect(opened).toEqual(["Connections"]);
  });

  // @req US-643, FR-1091
  it("acts on the selection with New group from, Locate, Duplicate and Select none", () => {
    const { sent, props } = open(SetupScreen, { selection: [1, 2] });
    expect(names("actions")).toEqual(["New group from 2", "Locate"]);
    expect(button("New group from 2").classList.contains("vb-primary")).toBe(false);
    expect(text(toggle("right"))).toBe("Properties (2)");
    click("Locate", bar());
    click("New group from 2", bar());
    expect(sent).toContainEqual({ type: "Locate", fixtures: [1, 2] });
    expect(sent).toContainEqual({ type: "SaveGroup", name: "Group 1", fixtures: [1, 2] });
    const before = sent.length;
    press(menu()[0]!);
    expect(sent.length).toBeGreaterThan(before);
    press(menu()[1]!);
    expect(props.ctx.selection).toEqual([]);
  });

  // @req US-643, FR-1083, FR-1092
  it("lists only the fixtures whose name, type or group matches", () => {
    open(SetupScreen);
    const input = type(search, "spot");
    expect(groups()).toEqual(["Movers"]);
    expect(tree().textContent).toContain("Spot 1");
    expect(tree().textContent).not.toContain("Par 1");
    type(search, "FRONT");
    expect(groups()).toEqual(["Front"]);
    expect(tree().textContent).toContain("Par 2");
    key(input, "Escape");
    expect(input.value).toBe("");
    expect(groups()).toEqual(["Front", "Movers", "No group"]);
    type(search, "nothing");
    expect(groups()).toEqual([]);
    expect(tree().textContent).toContain("No fixture matches");
  });

  // @req US-643, FR-1082, FR-1083, FR-1092
  it("searches only in Fixtures, keeps the text and remembers the sub-view", async () => {
    open(SetupScreen);
    type(search, "par");
    click("Addresses", bar());
    expect(zones()).not.toContain("search");
    click("Stage plan", bar());
    expect(zones()).not.toContain("search");
    click("Fixtures", bar());
    expect(field(search).value).toBe("par");
    click("Addresses", bar());
    await leave();
    open(SetupScreen);
    expect(button("Addresses", bar()).getAttribute("aria-selected")).toBe("true");
    click("Fixtures", bar());
    expect(field(search).value).toBe("par");
  });

  // @req US-643, FR-1087, FR-1093
  it("closes each panel with its toggle and remembers that", async () => {
    open(SetupScreen);
    press(toggle("left"));
    press(toggle("right"));
    expect(panel("Library")).toBeNull();
    expect(panel("Properties")).toBeNull();
    expect(toggle("left").getAttribute("aria-pressed")).toBe("false");
    await leave();
    open(SetupScreen);
    expect(panel("Library")).toBeNull();
    expect(panel("Properties")).toBeNull();
    press(toggle("right"));
    expect(panel("Properties")).not.toBeNull();
  });

  // @req US-643, FR-1087
  it("opens the panels as drawers below 1280 px, closed at first", () => {
    open(SetupScreen, { panels: "drawer" });
    expect(document.querySelector('[role="dialog"]')).toBeNull();
    press(toggle("left"));
    expect(document.querySelector('[role="dialog"]')!.textContent).toContain("To add");
    expect(toggle("left").getAttribute("aria-pressed")).toBe("true");
    press(toggle("left"));
    press(toggle("right"));
    expect(document.querySelector('[role="dialog"]')!.textContent).toContain("Select fixtures");
  });

  // @req US-643, FR-1093
  it("opens the library with the focus in its search from + Add fixtures", async () => {
    open(SetupScreen);
    press(toggle("left"));
    click("+ Add fixtures", bar());
    await tick();
    expect(panel("Library")).not.toBeNull();
    expect(document.activeElement?.getAttribute("aria-label")).toBe("Search the library");
  });

  // @req US-643, FR-1090, FR-1093
  it("opens a closed right panel for the group channels of a group", () => {
    open(SetupScreen);
    press(toggle("right"));
    press(document.querySelector('[title="Group channels and their routing"]') as HTMLElement);
    expect(panel("Group channels")).not.toBeNull();
  });
});

describe("the view bar of Channels", () => {
  const properties = () => panel("Properties");
  const header = (name: string) =>
    all('[title="Click or right-click for properties"]').find((h) =>
      h.textContent?.includes(name),
    ) as HTMLElement;

  // @req US-643, FR-1080, FR-1081, FR-1090, FR-1095
  it("holds universes, filters, search, count, actions, ? and the toggle", () => {
    open(ChannelsScreen);
    expect(all(".viewbar")).toHaveLength(1);
    expect(document.querySelector(".tbar")).toBeNull();
    expect(zones()).toEqual(["tabs", "filters", "search", "status", "actions", "help", "right"]);
    expect(names("tabs")).toEqual(["Universe 1", "Universe 2"]);
    expect(names("filters")).toEqual(["Used only", "All 512", "Both", "Groups", "Fixtures"]);
    expect(text(zone("status"))).toMatch(/^\d+ faders shown · 0 set by hand$/);
    expect(names("actions")).toEqual(["Group mixer", "Release all"]);
    expect(button("Release all", bar()).disabled).toBe(true);
    expect(field("Filter fixtures").placeholder).toBe("Name, type, group or channels 1-24");
    click("Group mixer", bar());
    expect(document.querySelector('[role="dialog"]')!.textContent).toContain("Group mixer");
  });

  // @req US-643, FR-1086, FR-1090, FR-1095
  it("shows the legend in the ? popover only", () => {
    open(ChannelsScreen);
    expect(bar().textContent).not.toContain("16-bit");
    click("Help", bar());
    expect(bar().querySelector(".vb-pop")!.textContent).toContain("set by hand");
    expect(bar().querySelector(".vb-pop")!.textContent).toContain(
      "16-bit: one fader for coarse and fine",
    );
    key(document.body, "Escape");
    expect(bar().textContent).not.toContain("16-bit");
  });

  // @req US-643, FR-1083, FR-1095
  it("filters with × and Escape and keeps the text", async () => {
    open(ChannelsScreen);
    type("Filter fixtures", "spot");
    expect(header("Par 1")).toBeUndefined();
    await leave();
    open(ChannelsScreen);
    expect(header("Par 1")).toBeUndefined();
    click("Clear filter", bar());
    expect(header("Par 1")).toBeDefined();
    key(type("Filter fixtures", "spot"), "Escape");
    expect(header("Par 1")).toBeDefined();
  });

  // @req US-643, FR-1087, FR-1096
  it("shows the properties of the clicked fixture and reopens them", () => {
    open(ChannelsScreen);
    expect(properties()!.textContent).toContain("Par 1");
    expect(toggle("right").getAttribute("aria-pressed")).toBe("true");
    press(header("Spot 1"));
    expect(properties()!.textContent).toContain("Spot 1");
    click("Close properties");
    expect(properties()).toBeNull();
    expect(toggle("right").getAttribute("aria-pressed")).toBe("false");
    press(toggle("right"));
    expect(properties()!.textContent).toContain("Spot 1");
    press(toggle("right"));
    press(header("Par 2"));
    expect(properties()!.textContent).toContain("Par 2");
    for (const label of ["Change patch in Setup", "Release this fixture", "Locate"]) {
      expect(properties()!.textContent).toContain(label);
    }
  });

  // @req US-643, FR-1082, FR-1087
  it("remembers the closed panel and the universe", async () => {
    open(ChannelsScreen);
    press(toggle("right"));
    click("Universe 2", bar());
    await leave();
    open(ChannelsScreen);
    expect(properties()).toBeNull();
    expect(button("Universe 2", bar()).getAttribute("aria-selected")).toBe("true");
  });

  // @req US-643, FR-1087
  it("opens the properties as a drawer below 1280 px, closed at first", () => {
    open(ChannelsScreen, { panels: "drawer" });
    expect(document.querySelector('[role="dialog"]')).toBeNull();
    press(toggle("right"));
    expect(document.querySelector('[role="dialog"]')!.textContent).toContain(
      "Release this fixture",
    );
  });
});

describe("the view bar of Connections", () => {
  const patched = () => ({ show: rig({ layouts: [layout, { ...layout, name: "Second" }] }) });
  const details = () => panel("Details");

  // @req US-643, FR-1080, FR-1081, FR-1101
  it("holds the name, pages, layout choice, ? and the toggle", () => {
    open(ConnectionsScreen, patched());
    expect(all(".viewbar")).toHaveLength(1);
    expect(zones()).toEqual(["name", "tabs", "filters", "help", "right"]);
    expect(text(zone("name"))).toBe("Connections");
    expect(names("tabs")).toEqual(["All", ...layout.pages.map((p) => p.name)]);
    expect(zone("filters").querySelector("select")).not.toBeNull();
    expect(text(toggle("right"))).toBe("Details");
  });

  // @req US-643, FR-1086, FR-1090, FR-1101
  it("shows the legend of the chip colours in the ? popover", () => {
    open(ConnectionsScreen, patched());
    expect(document.querySelector('[aria-label="Legend"]')).toBeNull();
    click("Help", bar());
    expect(bar().querySelector('[aria-label="Legend"]')!.textContent).toContain("Effect");
  });

  // @req US-643, FR-1087, FR-1090, FR-1101
  it("closes the details, remembers that and opens them for a choice", async () => {
    open(ConnectionsScreen, patched());
    expect(details()!.textContent).toContain("Click a fixture");
    press(toggle("right"));
    expect(details()).toBeNull();
    await leave();
    open(ConnectionsScreen, patched());
    expect(details()).toBeNull();
    press(document.querySelector('[title="What affects Par 1?"]') as HTMLElement);
    expect(details()!.textContent).toContain("What affects Par 1");
  });

  // @req US-643, FR-1087
  it("opens the details as a drawer below 1280 px", () => {
    open(ConnectionsScreen, { ...patched(), panels: "drawer" });
    expect(document.querySelector('[role="dialog"]')).toBeNull();
    press(toggle("right"));
    expect(document.querySelector('[role="dialog"]')!.textContent).toContain("Click a fixture");
    press(toggle("right"));
    expect(document.querySelector('[role="dialog"]')).toBeNull();
  });
});

describe("Settings and Projects", () => {
  // @req US-643, FR-1102
  it("have no view bar", () => {
    for (const screen of [SettingsScreen, ProjectsScreen] as Component<{ ctx: ScreenContext }>[]) {
      const ctx = {
        show: rig(),
        send: () => {},
        layout: "wide",
        width: 1440,
        panels: "side",
        master: { status: undefined, previous: null },
        network: { status: undefined, at: 0, unreachable: false },
        connected: true,
      } as unknown as ScreenContext;
      expect(render(screen, { props: { ctx } }).body).not.toContain("viewbar");
    }
  });
});
