// The view bar of Live, Signal flow and Effects, and on the phone
// (US-643, US-644).
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import LiveScreen from "../src/screens/LiveScreen.svelte";
import EffectsScreen from "../src/screens/EffectsScreen.svelte";
import SignalFlow from "../src/SignalFlow.svelte";
import type { ScreenContext } from "../src/screens/context";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { State } from "../src/protocol/State";
import { forgetSearches } from "../src/lib/viewbar";
import { liveProps } from "./fixtures/props.svelte";
import { layout, show } from "./fixtures/show";
import { make, state } from "./fixtures/effectscreen";
import { flowReport, flowShow } from "./fixtures/flow";
import { desk, flows } from "./fixtures/bycontrol";
import { all, button, click, text, must } from "./fixtures/dom";

let mounted: ReturnType<typeof mount> | undefined;

beforeEach(() => {
  window.localStorage.clear();
  forgetSearches();
});
afterEach(async () => {
  await leave();
  vi.useRealTimers();
  vi.restoreAllMocks();
});
async function leave() {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = "";
}

function open(screen: Component<{ ctx: ScreenContext }>, patch: Partial<ScreenContext> = {}) {
  const sent: ClientMessage[] = [];
  const opened: string[] = [];
  const props = liveProps<{ ctx: ScreenContext }>({
    ctx: {
      show: show({ layouts: [layout(2)] }),
      send: (m: ClientMessage) => sent.push(m),
      layout: "wide",
      width: 1440,
      height: 900,
      panels: "side",
      selection: [],
      select: () => {},
      open: (view: string) => opened.push(view),
      connected: true,
      section: undefined,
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
const items = () => all('[role^="menuitem"]', bar()) as HTMLButtonElement[];
const menu = () => {
  click("More actions", bar());
  return items();
};
const help = () => {
  click("Help", bar());
  return text(bar().querySelector('[role="note"]'));
};
const press = (b: Element) => {
  (b as HTMLElement).click();
  flushSync();
};
const dialog = (label: string) =>
  all('[role="dialog"], nav').find(
    (d) =>
      d.getAttribute("aria-label") === label ||
      text(document.getElementById(d.getAttribute("aria-labelledby") ?? "")) === label,
  );
const pointer = (target: Element, type: string) => {
  target.dispatchEvent(new Event(type, { bubbles: true }));
  flushSync();
};

describe("the view bar of Live", () => {
  // @req US-644, FR-1080, FR-1081, FR-1090, FR-1094
  it("holds the pages, Edit page, the menu and the panel toggles", () => {
    const { opened } = open(LiveScreen);
    expect(all(".viewbar")).toHaveLength(1);
    expect(zones()).toEqual(["tabs", "actions", "menu", "right"]);
    expect(names("tabs")).toEqual(["Show", "Page 2"]);
    expect(names("actions")).toEqual(["Edit page"]);
    expect(names("right")).toEqual(["Scenes", "Palettes · Brand", "Position"]);
    // The masters stay in their strip, without a toggle (FR-380).
    expect(document.body.textContent).toContain("Blackout");
    expect(bar().textContent).not.toContain("Blackout");
    press(must(menu().find((m) => text(m) === "Connections")));
    expect(opened).toEqual(["Connections"]);
  });

  // @req US-652, FR-1132
  it("names the current scene on the Scenes toggle", () => {
    open(LiveScreen, { show: show({ layouts: [layout(2)], current_scene: "Chorus" }) });
    click("Scenes · Chorus", bar());
    expect(dialog("Scenes")).toBeTruthy();
    click("Scenes · Chorus", bar());
    expect(dialog("Scenes")).toBeUndefined();
  });

  // @req US-644, FR-1087, FR-1094
  it("opens one right panel at a time and remembers it", async () => {
    open(LiveScreen);
    click("Palettes · Brand", bar());
    expect(button("Palettes · Brand").getAttribute("aria-pressed")).toBe("true");
    click("Scenes", bar());
    expect(button("Palettes · Brand").getAttribute("aria-pressed")).toBe("false");
    expect(dialog("Scenes")).toBeTruthy();
    expect(dialog("Palettes")).toBeUndefined();
    await leave();
    open(LiveScreen);
    expect(dialog("Scenes")).toBeTruthy();
    click("Scenes", bar());
    expect(dialog("Scenes")).toBeUndefined();
    await leave();
    open(LiveScreen);
    expect(dialog("Scenes")).toBeUndefined();
  });

  // @req US-644, FR-1082, FR-1094
  it("shows bar, beat, BPM and Launch on the Session page and keeps the sub-view", async () => {
    open(LiveScreen);
    click("Session", bar());
    const status = zone("status");
    expect(status.querySelector('[aria-label^="Bar "]')).not.toBeNull();
    expect(status.querySelector('[aria-label="Tempo in beats per minute"]')).not.toBeNull();
    expect(status.querySelector('[aria-label="Launch quantisation"]')).not.toBeNull();
    expect(zones()).not.toContain("actions");
    await leave();
    open(LiveScreen);
    expect(button("Session").getAttribute("aria-selected")).toBe("true");
    click("Page 2", bar());
    await leave();
    open(LiveScreen);
    expect(button("Page 2").getAttribute("aria-selected")).toBe("true");
  });

  // @req US-644, FR-1086, FR-1094
  it("starts editing on a hold, with status, hint in ?, + and Done", () => {
    vi.useFakeTimers();
    open(LiveScreen);
    const edit = button("Hold to edit this page", bar());
    pointer(edit, "pointerdown");
    pointer(edit, "pointerup");
    expect(text(zone("status"))).toBe("Hold the button to edit this page.");
    pointer(edit, "pointerdown");
    vi.advanceTimersByTime(700);
    flushSync();
    expect(text(zone("status"))).toBe("Editing page");
    expect(names("tabs")).toEqual(["Show", "Page 2", "Session", "+"]);
    expect(names("primary")).toEqual(["Done"]);
    expect(help()).toContain("Drag from the drawer onto an empty cell to add a control");
    expect(document.querySelector('[aria-label="Drawer"]')).not.toBeNull();
    expect(document.querySelector('[aria-label="Page"]')).not.toBeNull();
    click("Done", bar());
    expect(document.querySelector('[aria-label="Drawer"]')).toBeNull();
  });

  // @req US-644, FR-1088, FR-1094
  it("still enters edit mode when Edit page is held in the ⋯ menu", async () => {
    vi.spyOn(Element.prototype, "clientWidth", "get").mockReturnValue(400);
    vi.spyOn(Element.prototype, "scrollWidth", "get").mockImplementation(function (this: Element) {
      return this.querySelector('[data-zone="actions"]') ? 500 : 300;
    });
    open(LiveScreen);
    await Promise.resolve();
    flushSync();
    vi.useFakeTimers();
    click("More actions", bar());
    const edit = button("Hold to edit this page", bar());
    expect(edit.getAttribute("role")).toBe("menuitem");
    pointer(edit, "pointerdown");
    vi.advanceTimersByTime(700);
    flushSync();
    expect(document.querySelector('[aria-label="Drawer"]')).not.toBeNull();
    // The menu closes with the hold.
    expect(bar().querySelector('[role="menu"]')).toBeNull();
  });
});

function flow(props: Record<string, unknown> = {}) {
  const sent: ClientMessage[] = [];
  mounted = mount(SignalFlow, {
    target: document.body,
    props: {
      show: flowShow(),
      send: (m: ClientMessage) => sent.push(m),
      report: flowReport(),
      connected: true,
      panels: "side",
      ...props,
    },
  });
  flushSync();
  return sent;
}
const byControl = () => {
  const report = { query: { Fixtures: { fixtures: [1, 2, 3] } }, fixtures: flows() };
  flow({ show: desk() as State, report });
  click("By control", bar());
};
const search = (value: string) => {
  const field = must(bar().querySelector<HTMLInputElement>('[data-zone="search"] input'));
  field.value = value;
  field.dispatchEvent(new Event("input", { bubbles: true }));
  flushSync();
};

describe("the view bar of Signal flow", () => {
  // @req US-643, FR-1090, FR-1097, FR-1103
  it("holds sub-views, the option, search, count, ⋯ and Mix defaults, and no title", () => {
    flow();
    expect(all(".viewbar")).toHaveLength(1);
    expect(all("h1")).toEqual([]);
    expect(zones()).toEqual(["tabs", "filters", "search", "help", "menu", "right"]);
    expect(names("tabs")).toEqual(["By fixture", "By control"]);
    expect(text(zone("filters"))).toBe("Hide channels without a source");
    expect(names("right")).toEqual(["Mix defaults"]);
    search("42");
    expect(text(zone("status"))).toBe("2 fixtures match");
    expect(menu().map(text)).toEqual(["Collapse all", "Expand all"]);
  });

  // @req US-643, FR-1083, FR-1097
  it("has the three output filters and its own search in By control", () => {
    byControl();
    expect(names("filters")).toEqual(["All outputs", "Drives now 2", "Could drive 3"]);
    expect(menu().map(text)).toEqual(["Collapse all", "Expand all"]);
    search("U1.41");
    expect(text(zone("status"))).toBe("2 controls match");
    click("By fixture", bar());
    expect(must(bar().querySelector<HTMLInputElement>('[data-zone="search"] input')).value).toBe(
      "",
    );
    click("By control", bar());
    expect(must(bar().querySelector<HTMLInputElement>('[data-zone="search"] input')).value).toBe(
      "U1.41",
    );
  });

  // @req US-643, FR-1086, FR-1104
  it("keeps the description, the mute and solo hint and the legend in ?", () => {
    flow();
    expect(document.body.textContent).not.toContain("Every fixture channel with its sources");
    const fixture = help();
    expect(fixture).toContain(
      "Every fixture channel with its sources in priority order (drag to change) and its mix rule. Set by hand always wins. M mutes a fixture, S solos it.",
    );
    for (const name of ["Scene", "Control", "Effect", "By hand", "Processing"]) {
      expect(fixture).toContain(name);
    }
    click("Help", bar());
    click("By control", bar());
    const control = help();
    expect(control).toContain("Each card lists the output channels");
    expect(control).toContain("Processing");
  });

  // @req US-643, FR-1104
  it("heads the columns inside every open card", () => {
    flow();
    const head = text(all("article").find((a) => text(a).includes("SOURCES")));
    for (const heading of [
      "SOURCES · TOP = HIGHER PRIORITY",
      "MIX RULE",
      "PROCESSING",
      "MASTERS",
      "DMX OUTPUT",
    ]) {
      expect(head).toContain(heading);
    }
  });

  // @req US-643, FR-1104
  it("heads the columns of the cards of By control", () => {
    byControl();
    const head = all("span", must(document.querySelector("article .head")))
      .map(text)
      .join(" ")
      .trim();
    expect(head).toBe("OUTPUT CHANNEL · VIA ADDRESS STATUS SENDS OUTPUT");
  });

  // @req US-643, FR-1087, FR-1098
  it("changes the mix defaults in the right panel", async () => {
    const show = flowShow();
    const sent = flow({ show });
    expect(dialog("Mix defaults")).toBeUndefined();
    click("Mix defaults", bar());
    const select = must(must(dialog("Mix defaults")).querySelector<HTMLSelectElement>("select"));
    select.value = "Lowest";
    select.dispatchEvent(new Event("change", { bubbles: true }));
    expect(sent).toContainEqual(expect.objectContaining({ type: "SetMixDefault", rule: "Lowest" }));
    await leave();
    flow({ show });
    expect(dialog("Mix defaults")).toBeTruthy();
  });

  // @req US-643, FR-1089
  it("shows on the phone the sub-views, a search button and ⋯", () => {
    flow({ phone: true, panels: "sheet" });
    expect(zones()).toEqual(["tabs", "find", "menu"]);
    expect(names("tabs")).toEqual(["By fixture", "By control"]);
    click("Search", bar());
    expect(zones()).toEqual(["search", "close"]);
    search("42");
    expect(zones()).toEqual(["search", "status", "close"]);
    click("Close search", bar());
    expect(zones()).toEqual(["tabs", "find", "menu"]);
    click("More actions", bar());
    const pop = must(bar().querySelector('[role="menu"]'));
    expect(text(pop)).toContain("Hide channels without a source");
    expect(items().map(text)).toEqual(["Collapse all", "Expand all", "Mix defaults"]);
    // The legend stays reachable.
    expect(text(pop)).toContain("Processing");
    press(must(items()[2]));
    expect(must(dialog("Mix defaults")).className).toContain("sheet");
  });
});

const running = () =>
  state([make(), make({ name: "Second" }), make({ name: "Third" })], {
    running_effects: ["Wash chase", "Second", "Third"],
  });

describe("the view bar of Effects, In the show", () => {
  // @req US-644, FR-1081, FR-1084, FR-1090, FR-1099, FR-1103
  it("holds everything of the old rows in one bar, without a title", () => {
    const { sent } = open(EffectsScreen, { show: running() });
    expect(all(".viewbar")).toHaveLength(1);
    expect(all("h1")).toEqual([]);
    expect(zones()).toEqual(["left", "tabs", "search", "status", "actions", "primary"]);
    expect(names("left")).toEqual(["Groups and fixtures"]);
    expect(names("tabs")).toEqual(["In the show", "Definitions"]);
    expect(text(zone("status"))).toContain("3 of 3 in this show");
    expect(all('[aria-label$="(running list)"]', zone("status"))).toHaveLength(3);
    expect(names("primary")).toEqual(["+ Effect"]);
    expect(button("+ Effect").classList.contains("vb-primary")).toBe(true);
    click("Stop Second (running list)", bar());
    click("Stop all effects", bar());
    expect(sent).toContainEqual({ type: "StopEffect", name: "Second" });
    expect(sent).toContainEqual({ type: "StopAllEffects" });
    click("+ Effect", bar());
    expect(bar().querySelector('[aria-label="Definitions"][role="menu"]')).not.toBeNull();
  });

  // @req US-644, FR-1099
  it("opens the chips that do not fit from +N", async () => {
    vi.spyOn(Element.prototype, "clientWidth", "get").mockImplementation(function (this: Element) {
      return this.classList.contains("chips") ? 100 : 0;
    });
    vi.spyOn(Element.prototype, "scrollWidth", "get").mockImplementation(function (this: Element) {
      return this.classList.contains("chips") ? this.querySelectorAll(".chip").length * 90 : 0;
    });
    const { sent } = open(EffectsScreen, { show: running() });
    await Promise.resolve();
    flushSync();
    const status = zone("status");
    expect(all(".chip", status)).toHaveLength(1);
    click("+2", status);
    expect(all(".chip", status)).toHaveLength(3);
    click("Stop Third (running list)", status);
    expect(sent).toContainEqual({ type: "StopEffect", name: "Third" });
  });

  // @req US-644, FR-1087, FR-1099
  it("opens and closes Groups and fixtures with its toggle and remembers it", async () => {
    open(EffectsScreen, { show: running() });
    const list = () => document.querySelector('nav[aria-label="Groups and fixtures"]');
    expect(list()?.textContent).toContain("Drag one onto an effect to apply it");
    click("Groups and fixtures", bar());
    expect(list()).toBeNull();
    await leave();
    open(EffectsScreen, { show: running() });
    expect(list()).toBeNull();
  });

  // @req FR-987
  it("lists a fixture that is in two groups under both", () => {
    open(EffectsScreen, { show: state([], {}) });
    const rows = all('nav[aria-label="Groups and fixtures"] button').map(text);
    expect(rows.filter((r) => r.startsWith("Wash 1"))).toHaveLength(2);
  });

  // @req US-644, FR-1083, FR-1099
  it("finds an effect by the search of the bar", () => {
    open(EffectsScreen, { show: running() });
    search("second");
    expect(text(zone("status"))).toContain("1 of 3 in this show");
  });
});

describe("the view bar of Effects, Definitions", () => {
  // @req US-644, FR-1084, FR-1085, FR-1100
  it("has From library, + New effect and the rare actions in ⋯", () => {
    const { sent } = open(EffectsScreen, { show: running() });
    click("Definitions", bar());
    expect(all(".viewbar")).toHaveLength(1);
    expect(names("actions")).toEqual(["From library"]);
    expect(names("primary")).toEqual(["+ New effect"]);
    const list = must(document.querySelector('nav[aria-label="Effects"]'));
    expect(all("button", list).map(text)).toEqual(["Chase", "Flat"]);
    const rare = menu();
    expect(rare.map(text)).toEqual(["Store in library", "Rename", "Copy", "Delete"]);
    expect(rare.every((i) => !i.disabled)).toBe(true);
    press(must(rare[0]));
    expect(sent).toContainEqual({ type: "SaveEffectToLibrary", name: "Chase" });
    click("From library", bar());
    expect(sent).toContainEqual({ type: "ListEffectLibrary" });
  });

  // Switching the sub-view moves neither the sub-views nor the left column.
  // @req US-644, FR-1081, FR-1087, FR-1100
  it("keeps the zone before the sub-views and the left column of In the show", () => {
    open(EffectsScreen, { show: running() });
    const start = () => [zones().slice(0, 2), names("left"), names("tabs")];
    const before = start();
    click("Definitions", bar());
    expect(start()).toEqual(before);
    const held = must(zone("left").querySelector("button"));
    expect(held.disabled).toBe(true);
    expect(held.getAttribute("aria-hidden")).toBe("true");
    expect(held.classList.contains("vb-reserved")).toBe(true);
    // The definitions are the left column, the editor stands beside it.
    expect(document.querySelector('.defs > nav[aria-label="Effects"] + .scroll')).not.toBeNull();
    expect(document.querySelector('.scroll nav[aria-label="Effects"]')).toBeNull();
  });

  // The hint names only buttons that the editor has.
  // @req FR-1100, FR-1000
  it("describes the editor by the names of its buttons", () => {
    open(EffectsScreen, { show: running() });
    click("Definitions", bar());
    const hint = text(must(document.querySelector(".editor .heading p")));
    const buttons = all(".editor button").map(text);
    for (const name of ["+ Channel", "+ Built-in", "+ Add step", "Publish"]) {
      expect(hint).toContain(name);
    }
    for (const name of ["+ Channel", "+ Built-in", "+ Add step"]) expect(buttons).toContain(name);
  });

  // @req FR-821, FR-1085, FR-1100
  it("says where Store in library is when the library is empty", () => {
    open(EffectsScreen, { show: running(), effectLibrary: [] });
    click("Definitions", bar());
    click("From library", bar());
    expect(document.body.textContent).toContain("Store in library” in the ⋯ menu");
  });

  // @req US-644, FR-1085, FR-1100
  it("disables the rare actions without a definition", () => {
    open(EffectsScreen, { show: show() });
    click("Definitions", bar());
    expect(menu().map((i) => i.disabled)).toEqual([true, true, true, true]);
  });
});
