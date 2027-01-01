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
import { messages } from "../src/lib/messages.svelte";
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
  messages.reset();
});
afterEach(async () => {
  await leave();
  messages.reset();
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
      open: (view: string, section?: string) => opened.push(section ? `${view}/${section}` : view),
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
    expect(names("tabs")).toEqual(["‹", "Show", "Page 2", "›"]);
    expect(names("actions")).toEqual(["Edit page"]);
    expect(names("right")).toEqual(["Scenes · No scene", "Palettes · Brand", "Position"]);
    // The masters stay in their strip, without a toggle (FR-1621).
    expect(document.body.textContent).toContain("Blackout");
    expect(bar().textContent).not.toContain("Blackout");
    press(must(menu().find((m) => text(m) === "Connections")));
    // @req FR-1276
    expect(opened).toEqual(["Signal flow/Connections"]);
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
    click("Scenes · No scene", bar());
    expect(button("Palettes · Brand").getAttribute("aria-pressed")).toBe("false");
    expect(dialog("Scenes")).toBeTruthy();
    expect(dialog("Palettes")).toBeUndefined();
    await leave();
    open(LiveScreen);
    expect(dialog("Scenes")).toBeTruthy();
    click("Scenes · No scene", bar());
    expect(dialog("Scenes")).toBeUndefined();
    await leave();
    open(LiveScreen);
    expect(dialog("Scenes")).toBeUndefined();
  });

  // @req US-644, FR-1082, FR-1094
  it("keeps the sub-view", async () => {
    open(LiveScreen);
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
    expect(names("tabs")).toEqual(["‹", "Show", "Page 2", "+", "›"]);
    expect(names("primary")).toEqual(["Done"]);
    expect(help()).toMatch(/Drag from .*Controls .*onto an empty cell to add a control/i);
    expect(library()).not.toBeNull();
    expect(document.querySelector('[aria-label="Page"]')).not.toBeNull();
    click("Done", bar());
    expect(library()).toBeNull();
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
    expect(library()).not.toBeNull();
    // The menu closes with the hold.
    expect(bar().querySelector('[role="menu"]')).toBeNull();
  });
});

function startEdit() {
  vi.useFakeTimers();
  pointer(button("Hold to edit this page", bar()), "pointerdown");
  vi.advanceTimersByTime(700);
  flushSync();
}

const library = () => dialog("Controls") ?? document.querySelector('aside[aria-label="Controls"]');

describe("the controls library of Live", () => {
  function edit(patch: Partial<ScreenContext> = {}) {
    const view = open(LiveScreen, {
      show: show({
        layouts: [layout()],
        scenes: [
          { name: "Intro", fade_ms: 0, values: [] },
          { name: "Chorus", fade_ms: 0, values: [] },
          { name: "Spark", fade_ms: 0, values: [] },
        ],
        effects: {
          instances: [
            { name: "Strobe", definition: "Ramp", targets: [{ type: "Group", group: "Pars" }] },
          ],
        },
      }),
      ...patch,
    });
    startEdit();
    return view;
  }
  const branch = (label: string) =>
    must(
      all("button[aria-expanded]", must(library())).find((b) =>
        (b.getAttribute("aria-label") ?? text(b)).includes(label),
      ),
    );
  const item = (name: string) =>
    must(all("button:not([aria-expanded])", must(library())).find((b) => text(b).includes(name)));
  function search(value: string) {
    expect(library(), "Controls panel").toBeTruthy();
    const field = must(must(library()).querySelector<HTMLInputElement>("input[type=search]"));
    field.value = value;
    pointer(field, "input");
  }

  // @req US-902, FR-1620, FR-1621, FR-906
  it("replaces the strip with seven branches showing sizes and display descriptions before the page", () => {
    edit();
    expect(document.querySelector('[aria-label="Masters"]')).toBeNull();
    const panel = must(library());
    expect(
      panel.compareDocumentPosition(button("Empty cell, column 3, row 1")) &
        Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    for (const [label, name, size] of [
      ["Controls", "Fader", "1×3"],
      ["Displays", "Fixture plan", "3×2"],
      ["Scenes", "Intro", "1×1"],
      ["Effects", "Strobe", "1×1"],
      ["Groups", "Pars", "1×3"],
      ["Palettes", "Brand", "3×1"],
      ["Functions", "Next scene", "1×1"],
    ] as const) {
      if (branch(label).getAttribute("aria-expanded") !== "true") press(branch(label));
      expect(text(item(name)).replaceAll(" ", "")).toContain(size);
    }
    expect(text(panel)).toContain("The same tiles placed by stage position.");
    expect(text(panel)).toContain("One tile per fixture of a group");
    expect(text(panel)).toContain("Read-only bars for channels");
    expect(text(panel)).toContain("Tempo and beat, current scene");
  });

  // @req US-902, FR-1620
  it("finds par inside names across expanded branches and reports an empty search result", () => {
    edit();
    search("par");
    for (const label of ["Scenes", "Groups"])
      expect(branch(label).getAttribute("aria-expanded")).toBe("true");
    const results = () =>
      all("button:not([aria-expanded])", must(library()))
        .map(text)
        .filter((t) => /\d\s*×\s*\d/.test(t));
    expect(results().sort()).toEqual([
      expect.stringContaining("Pars"),
      expect.stringContaining("Spark"),
    ]);
    expect(text(library())).not.toMatch(/Spots|Intro|Fader/);
    search("absent-xyz");
    expect(results()).toEqual([]);
    expect(text(library())).toMatch(/no(?:thing| .*)? (?:found|match|results|items)/i);
    search("");
    expect(item("Fader")).toBeTruthy();
  });

  // @req US-902, FR-1620, FR-1087
  it("closes Controls from the left toggle, remembers the choice and opens it again", async () => {
    edit();
    expect(zones()).toContain("left");
    expect(names("left")).toContain("Controls");
    expect(button("Controls", bar()).getAttribute("aria-pressed")).toBe("true");
    click("Controls", bar());
    expect(library()).toBeNull();
    expect(button("Controls", bar()).getAttribute("aria-pressed")).toBe("false");
    expect(button("Empty cell, column 3, row 1")).toBeTruthy();
    await leave();
    edit();
    expect(library()).toBeNull();
    click("Controls", bar());
    expect(library()).toBeTruthy();
    click("Done", bar());
    expect(library()).toBeNull();
  });

  // @req US-902, FR-1620, FR-1087
  it("opens Controls as a drawer below 1280 pixels", () => {
    edit({ width: 1100, panels: "drawer" });
    if (!library()) click("Controls", bar());
    expect(dialog("Controls")?.getAttribute("aria-modal")).toBe("true");
    expect(item("Fader")).toBeTruthy();
  });

  // Give the jsdom grid eight columns and six rows of 100 pixels each.
  function drag(source: Element, x: number, y: number) {
    const grid = must(button("Empty cell, column 3, row 1").parentElement);
    vi.spyOn(grid, "getBoundingClientRect").mockReturnValue(new DOMRect(200, 100, 800, 600));
    source.dispatchEvent(
      new PointerEvent("pointerdown", { bubbles: true, clientX: 10, clientY: 10 }),
    );
    for (const type of ["pointermove", "pointerup"]) {
      window.dispatchEvent(new PointerEvent(type, { clientX: x, clientY: y }));
    }
    flushSync();
  }

  // @req US-902, FR-1620, FR-391
  it.each(["drag", "tap"])("creates and selects a Fader at the chosen cell by %s", (operation) => {
    const { sent, props } = edit();
    expect(library(), "Controls panel").toBeTruthy();
    const fader = item("Fader");
    if (operation === "drag") drag(fader, 450, 250);
    else {
      fader.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
      window.dispatchEvent(new PointerEvent("pointerup"));
      flushSync();
      click("Empty cell, column 3, row 2");
    }
    expect(sent).toHaveLength(1);
    const message = must(sent[0]);
    if (message.type !== "SetLayout") throw new Error("expected SetLayout");
    expect(must(message.layout.pages[0]).controls[2]).toMatchObject({
      kind: "Fader",
      x: 3,
      y: 2,
      w: 1,
      h: 3,
    });
    props.ctx.show = show({ layouts: [message.layout] });
    flushSync();
    expect(text(document.querySelector('[aria-label="Selected control"]'))).toContain("Fader");
    const selected = must(document.querySelector<HTMLElement>(".control.selected"));
    expect(selected.style.gridColumnStart).toBe("3");
    expect(selected.style.gridRowStart).toBe("2");
  });

  // @req US-902, FR-1620, FR-392
  it("adds a dragged scene to the button's existing targets", () => {
    const { sent } = edit();
    search("Chorus");
    drag(item("Chorus"), 250, 150);
    expect(sent).toHaveLength(1);
    const message = must(sent[0]);
    if (message.type !== "SetLayout") throw new Error("expected SetLayout");
    expect(must(message.layout.pages[0]).controls[0]?.targets).toEqual([
      { type: "Scene", name: "Intro" },
      { type: "Scene", name: "Chorus" },
    ]);
  });
  // The pointer events of a finger on an element; they bubble to the window.
  function touch(target: Element, type: string, x = 10, y = 10) {
    target.dispatchEvent(
      new PointerEvent(type, { bubbles: true, pointerType: "touch", clientX: x, clientY: y }),
    );
    flushSync();
  }

  // A tap as the browser does it: when the touched element has left the page
  // at the release, the click goes to the element beneath it.
  function tap(target: Element, beneath: Element = target) {
    touch(target, "pointerdown");
    touch(target, "pointerup");
    (target.isConnected ? target : beneath).dispatchEvent(
      new MouseEvent("click", { bubbles: true, detail: 1 }),
    );
    flushSync();
  }

  const cell = (row: number) => button(`Empty cell, column 3, row ${row}`);
  const drawerEdit = () => {
    const view = edit({ width: 1100, panels: "drawer" });
    click("Controls", bar());
    return view;
  };

  // @req US-902, FR-1620, FR-391, FR-392
  it.each([
    ["an empty cell", "Fader", () => cell(2)],
    ["a button with a scene", "Chorus", () => must(document.querySelector(".control .pick"))],
  ] as const)(
    "arms an item tapped in the drawer without placing it on %s beneath",
    (_, name, beneath) => {
      const { sent } = drawerEdit();
      if (name === "Chorus") search(name);
      tap(item(name), beneath());
      expect(sent).toEqual([]);
      expect(library()).toBeNull();
      tap(cell(2));
      expect(sent).toHaveLength(1);
      const message = must(sent[0]);
      if (message.type !== "SetLayout") throw new Error("expected SetLayout");
      const controls = must(message.layout.pages[0]).controls;
      expect(controls).toHaveLength(3);
      expect(controls[0]?.targets).toEqual([{ type: "Scene", name: "Intro" }]);
      expect(controls[2]).toMatchObject({ x: 3, y: 2 });
      tap(cell(5));
      expect(sent).toHaveLength(1);
    },
  );

  // @req US-902, FR-1620
  it.each([
    ["drawer", 1100],
    ["docked panel", 1440],
  ] as const)("names the armed item of the %s and disarms it with Cancel", (panels, width) => {
    const { sent } = panels === "drawer" ? drawerEdit() : edit({ width });
    const notice = () =>
      all('[role="status"]')
        .map(text)
        .find((t) => t.includes("Chorus"));
    // The click of the tap is left out where it would land beneath the drawer.
    const armChorus = () => {
      if (!library()) click("Controls", bar());
      search("Chorus");
      tap(item("Chorus"), document.body);
    };
    expect(notice()).toBeUndefined();
    armChorus();
    if (panels === "drawer") expect(library()).toBeNull();
    expect(notice()).toMatch(/cell/i);
    expect(notice()).toMatch(/control/i);
    expect(notice()).toMatch(/target/i);
    click("Cancel");
    expect(notice()).toBeUndefined();
    tap(cell(2));
    expect(sent).toEqual([]);
    armChorus();
    expect(notice()).toBeTruthy();
    tap(cell(2));
    expect(sent).toHaveLength(1);
    expect(notice()).toBeUndefined();
  });

  // @req US-902, FR-1620, FR-391
  it.each(["pointerup", "pointercancel"])(
    "keeps an item dragged out of the drawer in the page until %s",
    (release) => {
      const { sent } = drawerEdit();
      vi.spyOn(must(cell(1).parentElement), "getBoundingClientRect").mockReturnValue(
        new DOMRect(200, 100, 800, 600),
      );
      const fader = item("Fader");
      touch(fader, "pointerdown");
      touch(fader, "pointermove", 100, 40);
      expect(fader.isConnected).toBe(true);
      touch(fader, "pointermove", 450, 250);
      expect(fader.isConnected).toBe(true);
      expect(sent).toEqual([]);
      touch(fader, release, 450, 250);
      if (release === "pointercancel") {
        expect(sent).toEqual([]);
        return;
      }
      expect(sent).toHaveLength(1);
      const message = must(sent[0]);
      if (message.type !== "SetLayout") throw new Error("expected SetLayout");
      expect(must(message.layout.pages[0]).controls[2]).toMatchObject({
        kind: "Fader",
        x: 3,
        y: 2,
      });
      expect(library()).toBeNull();
    },
  );
});

describe("layout selection in the Live view bar", () => {
  const main = () => ({ ...layout(), name: "Main" });
  const second = () => ({
    ...layout(),
    name: "Layout 2",
    pages: [{ name: "Page 1", controls: [] }],
  });
  const picker = () => bar().querySelector<HTMLSelectElement>('select[aria-label="Layout"]');
  const choose = (name: string) => {
    const list = must(picker());
    list.value = name;
    pointer(list, "change");
  };

  // @req US-904, FR-1624, FR-1615
  it("adds and shows an empty Layout 2 and confirms Main is still available unchanged", () => {
    const { sent, props } = open(LiveScreen, { show: show({ layouts: [main()] }) });
    startEdit();
    click("+ New layout");
    expect(sent).toEqual([{ type: "SetLayout", layout: second() }]);
    expect(messages.current).toMatchObject({
      kind: "confirm",
      text: "Layout “Layout 2” added. “Main” is still in the list of layouts.",
    });
    expect(props.ctx.show.layouts).toEqual([main()]);
    props.ctx.show = show({ layouts: [main(), second()] });
    flushSync();
    expect(must(picker()).value).toBe("Layout 2");
    expect(all(".control")).toHaveLength(0);
    expect(button("Page 1").getAttribute("aria-selected")).toBe("true");
    choose("Main");
    expect(all(".control")).toHaveLength(2);
    expect(sent).toHaveLength(1);
  });

  // @req US-904, FR-1624
  it("skips a layout number already in use", () => {
    const { sent } = open(LiveScreen, {
      show: show({ layouts: [main(), { ...second(), name: "Layout 3" }] }),
    });
    startEdit();
    click("+ New layout");
    expect(sent).toMatchObject([{ type: "SetLayout", layout: { name: "Layout 4" } }]);
  });

  // @req US-904, FR-1624, FR-042
  it("lists all layouts and switches from Layout 2 to Main on this device only", async () => {
    const project = show({ layouts: [second(), main(), { ...second(), name: "Other" }] });
    const { sent } = open(LiveScreen, { show: project });
    expect(picker(), "Layout list").toBeTruthy();
    expect(all("option", must(picker())).map(text).sort()).toEqual(["Layout 2", "Main", "Other"]);
    expect(must(picker()).value).toBe("Layout 2");
    choose("Main");
    expect(must(picker()).value).toBe("Main");
    expect(button("Show", bar()).getAttribute("aria-selected")).toBe("true");
    expect(sent).toEqual([]);
    await leave();
    open(LiveScreen, { show: project });
    expect(must(picker()).value).toBe("Main");
    await leave();
    localStorage.clear();
    open(LiveScreen, { show: project });
    expect(must(picker()).value).toBe("Layout 2");
  });

  // @req US-904, FR-1624
  it("hides the layout list for a single layout", () => {
    open(LiveScreen, { show: show({ layouts: [main()] }) });
    expect(picker()).toBeNull();
    startEdit();
    expect(picker()).toBeNull();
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
    expect(names("tabs")).toEqual(["By fixture", "By control", "Connections"]);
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
      "Every fixture channel with its sources in priority order (drag to change) and its mix rule. Set by hand always wins. M on a fixture mutes its light, S solos it; M on a source row takes that source out of the mix.",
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
    const head = text(all("article").find((a) => text(a).includes("Sources")));
    for (const heading of [
      "Sources · top = higher priority",
      "Mix rule",
      "Processing",
      "Masters",
      "Output",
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
    expect(head).toBe("Output channel · via Address Status Sends Output");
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
    expect(names("tabs")).toEqual(["By fixture", "By control", "Connections"]);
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

describe("the view bar of Effects", () => {
  // @req US-708, FR-1081, FR-1084, FR-1090, FR-1103, FR-1300
  it("holds everything of the old rows in one bar, without a title", () => {
    const { sent } = open(EffectsScreen, { show: running() });
    expect(all(".viewbar")).toHaveLength(1);
    expect(all("h1")).toEqual([]);
    expect(zones()).toEqual(["left", "search", "status", "actions", "primary", "right"]);
    expect(names("left")).toEqual(["Effects"]);
    expect(names("right")).toEqual(["Groups and fixtures"]);
    expect(text(zone("status"))).toContain("3 of 3 in this project");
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

  // @req US-708, FR-1300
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

  // @req US-708, FR-1087, FR-1301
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

  // @req US-708, FR-1083, FR-1302
  it("finds an effect by the search of the bar", () => {
    open(EffectsScreen, { show: running() });
    search("second");
    expect(text(zone("status"))).toContain("1 of 3 in this project");
  });
});

describe("the editor of a definition in Effects", () => {
  const chase = () => {
    const pick = all(".pick").find((b) => text(b).startsWith("Chase "));
    press(must(pick));
  };

  // The hint names only buttons that the editor has.
  // @req FR-1000
  it("describes the editor by the names of its buttons", () => {
    open(EffectsScreen, { show: running() });
    chase();
    const hint = text(must(document.querySelector(".editor .heading p")));
    const buttons = all(".editor button").map(text);
    for (const name of ["+ Channel", "+ Built-in", "+ Add step", "Publish"]) {
      expect(hint).toContain(name);
    }
    for (const name of ["+ Channel", "+ Built-in", "+ Add step"]) expect(buttons).toContain(name);
  });
});
