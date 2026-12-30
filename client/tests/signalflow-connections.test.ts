// Connections as the third sub-view of Signal flow (US-704, ADR-0137).
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { MORE_LIST, drawnWide } from "../src/lib/phone";
import { MORE_ITEMS, SHOW_MENU, WIDE_SCREENS } from "../src/lib/shell";
import { SCREENS } from "../src/screens";
import LiveScreen from "../src/screens/LiveScreen.svelte";
import SetupScreen from "../src/screens/SetupScreen.svelte";
import SignalFlowScreen from "../src/screens/SignalFlowScreen.svelte";
import type { ScreenContext } from "../src/screens/context";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import { all, button, click, must, text } from "./fixtures/dom";
import { liveProps } from "./fixtures/props.svelte";
import { layout, show } from "./fixtures/show";

let mounted: ReturnType<typeof mount> | undefined;

beforeEach(() => window.localStorage.clear());
afterEach(leave);

async function leave() {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = "";
}

const twoLayouts = () => show({ layouts: [layout(2), { ...layout(2), name: "Second" }] });

function open(screen: Component<{ ctx: ScreenContext }>, patch: Partial<ScreenContext> = {}) {
  const sent: ClientMessage[] = [];
  const opened: [string, string | undefined][] = [];
  const props = liveProps<{ ctx: ScreenContext }>({
    ctx: {
      show: twoLayouts(),
      send: (m: ClientMessage) => sent.push(m),
      layout: "wide",
      width: 1440,
      height: 900,
      panels: "side",
      selection: [],
      select: () => {},
      open: (view: string, section?: string) => opened.push([view, section]),
      library: { found: undefined, manufacturers: [], opened: undefined },
      flow: undefined,
      connected: true,
      section: undefined,
      ...patch,
    } as unknown as ScreenContext,
  });
  mounted = mount(screen, { target: document.body, props });
  flushSync();
  return { sent, opened };
}
const connections = (patch: Partial<ScreenContext> = {}) =>
  open(SignalFlowScreen, { section: "Connections", ...patch });

const bar = () => document.querySelector(".viewbar") as HTMLElement;
const zones = () => all("[data-zone]", bar()).map((z) => z.getAttribute("data-zone"));
const zone = (name: string) => bar().querySelector(`[data-zone="${name}"]`) as HTMLElement;
const tabs = () => all('[role="tab"]', bar()).map(text);
const chosen = () => text(bar().querySelector('[role="tab"][aria-selected="true"]'));
const tab = (name: string) => {
  (must(all('[role="tab"]', bar()).find((t) => text(t) === name)) as HTMLElement).click();
  flushSync();
};
const matrix = () =>
  document.querySelector('table[aria-label="Connection matrix of controls and fixtures"]');
const rows = () => all("tbody tr", must(matrix())).length;
const details = () => document.querySelector('aside[aria-label="Details"]');
const pageSelect = () => {
  const labelled = all("label", document.body).find((l) => text(l).startsWith("Page"));
  return must(labelled?.querySelector("select"));
};
const pick = (title: string) => {
  must(document.querySelector<HTMLElement>(`[title="${title}"]`)).click();
  flushSync();
};

describe("Connections as a sub-view of Signal flow", () => {
  // @req US-704, FR-1273
  it("is the third sub-view and shows the matrix, and is shown again next time", async () => {
    open(SignalFlowScreen);
    expect(tabs()).toEqual(["By fixture", "By control", "Connections"]);
    expect(matrix()).toBeNull();
    tab("Connections");
    expect(chosen()).toBe("Connections");
    expect(matrix()).not.toBeNull();
    expect(all(".viewbar")).toHaveLength(1);
    await leave();
    open(SignalFlowScreen);
    expect(matrix()).not.toBeNull();
    tab("By fixture");
    expect(matrix()).toBeNull();
  });

  // @req US-704, FR-1273
  it("shows the columns and the details of a fixture", () => {
    connections();
    expect(all("thead th.column")).toHaveLength(twoLayouts().fixtures.length);
    pick("What affects Par 1?");
    expect(text(details())).toContain("What affects Par 1");
  });

  // @req US-830, FR-1480
  it("watches the chosen fixture for the mix rules of its channels", () => {
    const { sent } = connections();
    expect(sent).toEqual([]);
    pick("What affects Par 1?");
    const fixtures = [twoLayouts().fixtures[0]?.id];
    expect(sent).toEqual([{ type: "WatchFlow", query: { Fixtures: { fixtures } } }]);
    pick("What affects Par 1?");
    expect(sent.at(-1)).toEqual({ type: "WatchFlow", query: null });
  });

  // @req US-704, FR-1274
  it("changes nothing in the show", () => {
    const { sent } = connections();
    pick("What affects Par 1?");
    (must(document.querySelector("tbody th button")) as HTMLElement).click();
    flushSync();
    expect(sent.filter((m) => m.type !== "WatchFlow")).toEqual([]);
    expect(all("input, textarea", must(document.querySelector(".board-root")))).toEqual([]);
    expect(all('[draggable="true"]')).toEqual([]);
  });

  // @req US-704, FR-1275
  it("has sub-views, page and layout drop-downs, the legend and Details", () => {
    connections();
    expect(zones()).toEqual(["tabs", "filters", "help", "right"]);
    expect(all("select", zone("filters"))).toHaveLength(2);
    expect(all("option", pageSelect()).map(text)).toEqual([
      "All",
      ...layout(2).pages.map((p) => p.name),
    ]);
    expect(all("button", zone("right")).map(text)).toEqual(["Details"]);
    click("Help", bar());
    expect(text(bar().querySelector('[aria-label="Legend"]'))).toContain("Effect");
  });

  // @req US-704, FR-1275
  it("has no layout drop-down where the show has one layout", () => {
    connections({ show: show({ layouts: [layout(2)] }) });
    expect(all("select", zone("filters"))).toHaveLength(1);
  });

  // @req US-704, FR-1275
  it("shows one page and keeps that choice", async () => {
    connections();
    expect(rows()).toBeGreaterThan(0);
    const select = pageSelect();
    // The second page has no control.
    select.value = "1";
    select.dispatchEvent(new Event("change", { bubbles: true }));
    flushSync();
    expect(matrix()).toBeNull();
    await leave();
    connections();
    expect(pageSelect().value).toBe("1");
  });

  // @req US-704, FR-1275
  it("remembers Details and Mix defaults each on their own", () => {
    connections();
    expect(details()).not.toBeNull();
    click("Details", bar());
    expect(details()).toBeNull();
    tab("By fixture");
    click("Mix defaults", bar());
    expect(document.body.textContent).toContain("Mix defaults");
    tab("Connections");
    expect(details()).toBeNull();
    expect(all("button", zone("right")).map(text)).toEqual(["Details"]);
    expect(document.querySelector('[role="dialog"]')).toBeNull();
    tab("By control");
    expect(button("Mix defaults", bar()).getAttribute("aria-pressed")).toBe("true");
  });
});

describe("the details of Connections", () => {
  // @req US-643, US-704, FR-1087, FR-1275
  it("closes the details, remembers that and opens them for a choice", async () => {
    connections();
    expect(text(details())).toContain("Choose a fixture");
    click("Details", bar());
    await leave();
    connections();
    expect(details()).toBeNull();
    pick("What affects Par 1?");
    expect(text(details())).toContain("What affects Par 1");
  });

  // @req US-643, US-704, FR-1087, FR-1275
  it("opens the details as a drawer below 1280 px", () => {
    connections({ panels: "drawer" });
    expect(document.querySelector('[role="dialog"]')).toBeNull();
    click("Details", bar());
    expect(text(document.querySelector('[role="dialog"]'))).toContain("Choose a fixture");
    click("Details", bar());
    expect(document.querySelector('[role="dialog"]')).toBeNull();
  });
});

describe("the ways to Connections", () => {
  // @req US-704, FR-1276
  it("opens Signal flow with Connections from ⋯ of Live", () => {
    const { opened } = open(LiveScreen);
    click("More actions", bar());
    click("Connections", bar());
    expect(opened).toEqual([["Signal flow", "Connections"]]);
  });

  // @req US-704, FR-1276
  it("opens it from ⋯ of Setup and from the Connections link of Setup", async () => {
    const { opened } = open(SetupScreen);
    click("More actions", bar());
    click("Connections", bar());
    await leave();
    // The link is in the toolbar of Setup on the phone.
    const phone = open(SetupScreen, { layout: "phone", width: 390, panels: "sheet" });
    click("Connections", must(document.querySelector(".toolbar")));
    opened.push(...phone.opened);
    expect(opened).toEqual([
      ["Signal flow", "Connections"],
      ["Signal flow", "Connections"],
    ]);
  });

  // @req US-704, FR-1276
  it("chooses Connections whatever sub-view was shown last", () => {
    window.localStorage.setItem("dmx.viewbar.Signal flow.tab", "control");
    connections();
    expect(chosen()).toBe("Connections");
    expect(matrix()).not.toBeNull();
  });

  // @req US-704, FR-1277
  it("has no view of its own, wide or in More", () => {
    expect(Object.keys(SCREENS)).not.toContain("Connections");
    expect([...WIDE_SCREENS, ...SHOW_MENU, ...MORE_ITEMS]).not.toContain("Connections");
    expect(MORE_LIST.map((m) => m.name)).not.toContain("Connection matrix");
  });

  // @req US-704, FR-1277
  it("is reached on the phone in Signal flow, the matrix scrolling sideways", () => {
    expect(drawnWide("Signal flow")).toBe(false);
    open(SignalFlowScreen, { layout: "phone", width: 390, height: 844, panels: "sheet" });
    expect(tabs()).toEqual(["By fixture", "By control", "Connections"]);
    tab("Connections");
    expect(matrix()).not.toBeNull();
    expect(zones()).toEqual(["tabs", "menu"]);
    click("More actions", bar());
    expect(pageSelect()).not.toBeNull();
    click("Details", bar());
    expect(document.querySelector('[role="dialog"]')).not.toBeNull();
  });
});

describe("the names of controls in Connections", () => {
  // @req FR-396, FR-720
  it.each(["", "   "])("shows the internal name for the blank label %j", (label) => {
    const fader = { name: "Fader 1", label, kind: "Fader", x: 1, y: 1, w: 1, h: 3 } as const;
    const layouts = [{ name: "Live", pages: [{ name: "Page 1", controls: [fader] }] }];
    connections({ show: show({ layouts } as unknown as Parameters<typeof show>[0]) });
    const named = must(document.querySelector("tbody th button"));
    expect(text(named.querySelector("strong"))).toBe("Fader 1");
    expect(named.getAttribute("title")).toBe("Fader 1");
  });
});
