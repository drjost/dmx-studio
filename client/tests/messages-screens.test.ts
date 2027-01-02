// The table of the message bar (FR-1613 to FR-1619): what each view and the shell
// hand to the bar instead of drawing a band of their own (ADR-0187).
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App from "../src/App.svelte";
import MessageBar from "../src/components/MessageBar.svelte";
import PhoneEffects from "../src/phone/PhoneEffects.svelte";
import PhoneMore from "../src/phone/PhoneMore.svelte";
import PhoneSetup from "../src/phone/PhoneSetup.svelte";
import Projects from "../src/Projects.svelte";
import EffectsScreen from "../src/screens/EffectsScreen.svelte";
import LiveScreen from "../src/screens/LiveScreen.svelte";
import SetupScreen from "../src/screens/SetupScreen.svelte";
import type { ScreenContext } from "../src/screens/context";
import { operateButton } from "../src/lib/controls";
import { messages } from "../src/lib/messages.svelte";
import { leftOutText } from "../src/lib/pages";
import { placeDuplicates } from "../src/lib/setup";
import { forgetSearches } from "../src/lib/viewbar";
import type { Control } from "../src/protocol/Control";
import type { Layout } from "../src/protocol/Layout";
import type { State } from "../src/protocol/State";
import { make, state as effects } from "./fixtures/effectscreen";
import { liveProps } from "./fixtures/props.svelte";
import { fixture, layout, show } from "./fixtures/show";
import { all, button, click, must, text } from "./fixtures/dom";

let mounted: ReturnType<typeof mount>[] = [];

beforeEach(() => {
  localStorage.clear();
  sessionStorage.clear();
  forgetSearches();
  messages.reset();
});

afterEach(async () => {
  for (const view of mounted) await unmount(view);
  mounted = [];
  document.body.innerHTML = "";
  localStorage.clear();
  messages.reset();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

/** Mounts a screen with the context of a wide window. */
function open(screen: Component<{ ctx: ScreenContext }>, patch: Partial<ScreenContext> = {}) {
  const props = liveProps<{ ctx: ScreenContext }>({
    ctx: {
      show: show(),
      send: () => {},
      layout: "wide",
      width: 1440,
      height: 900,
      panels: "side",
      selection: [],
      select: () => {},
      open: () => {},
      projects: undefined,
      library: { found: undefined, manufacturers: [], opened: undefined },
      section: undefined,
      master: { status: undefined, previous: null },
      nodes: undefined,
      network: { status: undefined, at: 0, unreachable: false },
      connected: true,
      ...patch,
    } as unknown as ScreenContext,
  });
  mounted.push(mount(screen, { target: document.body, props }));
  flushSync();
  return props;
}

/** The message is in the bar, with this kind, and the view draws no text of it itself. */
function inBarOnly(kind: "hint" | "confirm" | "error", words: string | RegExp) {
  flushSync();
  expect(messages.current?.kind).toBe(kind);
  expect(messages.current?.text).toMatch(words);
  expect(text(document.body)).not.toMatch(words);
}

const change = (input: HTMLInputElement, value: string) => {
  input.value = value;
  input.dispatchEvent(new Event("input", { bubbles: true }));
  input.dispatchEvent(new Event("change", { bubbles: true }));
  flushSync();
};
const named = (selector: string, name: string) =>
  must(all(selector).find((e) => text(e) === name)) as HTMLElement;
const press = (element: Element) => {
  (element as HTMLElement).click();
  flushSync();
};

/** Every address of every universe is in use, so nothing can be added. */
const full = () =>
  show({
    fixtures: Array.from({ length: 64 }, (_, i) => ({
      ...fixture(
        i + 1,
        `Full ${i + 1}`,
        Array.from({ length: 512 }, () => "Intensity"),
        1,
      ),
      universe: i + 1,
    })),
    groups: [{ name: "Pars", fixtures: [1] }],
  });

describe("refused actions in Setup", () => {
  // @req US-899, FR-1613
  it("says in the bar why a library mode dropped on a group was not added", () => {
    open(SetupScreen, { show: full() });
    const drop = new Event("drop", { bubbles: true, cancelable: true });
    const entry = { key: null, typeName: "Par", mode: "512ch", channels: 512 };
    Object.defineProperty(drop, "dataTransfer", {
      value: {
        types: ["application/x-dmx-mode"],
        getData: (type: string) => (type === "application/x-dmx-mode" ? JSON.stringify(entry) : ""),
      },
    });
    must(document.querySelector(".header")).dispatchEvent(drop);
    inBarOnly("error", /nothing was added/);
  });

  // @req US-899, FR-1613
  it("says in the bar why the selection was not duplicated", () => {
    const rig = full();
    expect(placeDuplicates(rig, [1]).error).not.toBeNull();
    open(SetupScreen, { show: rig, selection: [1] });
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "d", ctrlKey: true, bubbles: true }));
    inBarOnly("error", /nothing was duplicated/);
  });

  // @req US-899, US-901, FR-1613, FR-1619
  it("says in the bar why the phone did not duplicate a fixture", () => {
    open(PhoneSetup, { show: full(), layout: "phone" });
    press(
      must(all("button").find((b) => text(b).includes("Full 1 ") || text(b).endsWith("Full 1"))),
    );
    press(must(all("button").find((b) => text(b).startsWith("Duplicate"))));
    inBarOnly("error", /nothing was duplicated/);
  });
});

describe("Setup notices and imports", () => {
  // @req US-899, FR-1613, FR-1616
  it("draws no band about universes without a node after adding fixtures", () => {
    open(SetupScreen, { show: show({ groups: [{ name: "Pars", fixtures: [1] }] }) });
    const drop = new Event("drop", { bubbles: true, cancelable: true });
    Object.defineProperty(drop, "dataTransfer", {
      value: {
        types: ["application/x-dmx-mode"],
        getData: (type: string) =>
          type === "application/x-dmx-mode"
            ? JSON.stringify({ key: null, typeName: "Par", mode: "4ch", channels: 4 })
            : "",
      },
    });
    must(document.querySelector(".header")).dispatchEvent(drop);
    flushSync();
    expect(text(document.body)).not.toContain("the added fixtures get no light");
  });

  // @req US-899, FR-1613
  it.each([
    ["confirm", 201, '{"manufacturer":"Acme","name":"Spot"}', /Imported “Spot” by Acme/],
    ["error", 400, "spot.gdtf: not a GDTF file.", /not a GDTF file/],
  ] as const)(
    "gives the result of a fixture file import to the bar as %s",
    async (kind, status, body, words) => {
      vi.stubGlobal("fetch", async () => new Response(body, { status }));
      open(SetupScreen);
      const input = must(document.querySelector<HTMLInputElement>('input[type="file"]'));
      Object.defineProperty(input, "files", {
        configurable: true,
        value: [new File(["x"], "spot.gdtf")],
      });
      input.dispatchEvent(new Event("change", { bubbles: true }));
      await vi.waitFor(() => expect(messages.current?.text).toMatch(words));
      inBarOnly(kind, words);
    },
  );
});

describe("Live page", () => {
  const live = (layouts: Layout[]) => open(LiveScreen, { show: show({ layouts }) });
  const editMode = () => {
    vi.useFakeTimers();
    const hold = button("Hold to edit this page");
    hold.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    vi.advanceTimersByTime(700);
    flushSync();
    vi.useRealTimers();
  };

  // @req US-903, FR-1622, FR-1623
  it("adds a bottom row to the shown page alone and sends that layout", () => {
    const desk = layout(2);
    const send = vi.fn();
    open(LiveScreen, { show: show({ layouts: [desk] }), send });
    editMode();
    click("Add row");
    expect(send).toHaveBeenCalledWith({
      type: "SetLayout",
      layout: {
        ...desk,
        pages: [expect.objectContaining({ name: "Show", rows: 7 }), desk.pages[1]],
      },
    });
  });

  // @req US-903, FR-1623
  it("names the control occupying the last column and sends no smaller layout", () => {
    const desk = layout();
    must(desk.pages[0]).controls = [{ name: "Mixer", kind: "Button", x: 7, y: 1, w: 2, h: 1 }];
    const send = vi.fn();
    open(LiveScreen, { show: show({ layouts: [desk] }), send });
    editMode();
    click("Remove column");
    inBarOnly("error", /Mixer.*7 × 6/);
    expect(send).not.toHaveBeenCalledWith(expect.objectContaining({ type: "SetLayout" }));
  });

  // @req US-903, FR-1622, FR-1623
  it.each([
    [3, 3, "Remove", "Add"],
    [16, 12, "Add", "Remove"],
  ] as const)(
    "disables only the size buttons at the %i × %i limit",
    (columns, rows, blocked, allowed) => {
      const desk = layout();
      Object.assign(must(desk.pages[0]), { columns, rows });
      live([desk]);
      editMode();
      for (const axis of ["column", "row"]) {
        expect(button(`${blocked} ${axis}`).disabled).toBe(true);
        expect(button(`${allowed} ${axis}`).disabled).toBe(false);
      }
    },
  );

  // @req US-899, FR-1613
  it("gives a refused edit to the bar", () => {
    live([layout(2)]);
    editMode();
    change(
      must(document.querySelector<HTMLInputElement>('input[aria-label="Page name"]')),
      "Page 2",
    );
    inBarOnly("error", /Another page is already called “Page 2”/);
  });

  // @req US-899, FR-1613
  it("gives the controls left out of a page to the bar", () => {
    const desk = layout();
    must(desk.pages[0]).left_out = ["Extra", "Wide"];
    live([desk]);
    editMode();
    inBarOnly("hint", must(leftOutText(must(desk.pages[0]))));
  });

  // @req US-899, FR-1615
  it("confirms an added page", () => {
    live([layout(2)]);
    editMode();
    click("Add a page");
    inBarOnly("confirm", /Page “Page 3” added\./);
  });

  // @req US-899, FR-1615, US-904, FR-1624
  it("confirms the first layout as Layout 1", () => {
    live([]);
    click("+ New layout");
    inBarOnly("confirm", /^Layout “Layout 1” added\.$/);
  });
});

describe("projects", () => {
  // @req US-899, FR-1615
  it("confirms an added project", () => {
    mounted.push(
      mount(Projects, {
        target: document.body,
        props: { show: show(), projects: undefined, send: () => {} },
      }),
    );
    flushSync();
    const name = must(document.querySelector<HTMLInputElement>('input[placeholder="name"]'));
    change(name, "Gala 2");
    click("Create");
    inBarOnly("confirm", /Project “Gala 2” added\./);
  });
});

describe("Effects", () => {
  const rig = (patch: Partial<State> = {}) => effects([make()], patch);
  const inTree = (name: string) =>
    press(
      must(
        all('nav[aria-label="Definitions and effects"] [data-effect] > .node .pick').find((b) =>
          text(b).startsWith(name),
        ),
      ),
    );

  // @req US-899, FR-1613, FR-1615
  it("confirms an added definition", () => {
    const props = open(EffectsScreen, { show: rig() });
    press(named("button", "+ New definition"));
    flushSync();
    expect(messages.current, "nothing is added before the server answers").toBeNull();
    const next = rig();
    const defined = must(must(next.effects).definitions);
    defined.push({ ...must(defined[0]), name: "Effect 1" });
    props.ctx = { ...props.ctx, show: next };
    inBarOnly("confirm", /Definition “Effect 1” added\./);
  });

  // @req US-899, FR-1615
  it("confirms an added step", () => {
    open(EffectsScreen, { show: rig() });
    inTree("Chase");
    click("Step library");
    const panel = must(document.querySelector('nav[aria-label="Step library"]'));
    const make = must(panel.querySelector('button[aria-label$="old Make"]'));
    if (make.getAttribute("aria-expanded") === "false") press(make);
    click("Add Wave", panel);
    inBarOnly("confirm", /Step [^.]{0,40}added\./);
  });

  // @req US-899, FR-1613
  it("gives a stored definition to the bar", () => {
    open(EffectsScreen, { show: rig() });
    click("More for Chase");
    press(named('[role="menuitem"]', "Store in library"));
    inBarOnly("confirm", /“Chase” is stored in the library/);
  });

  // @req US-899, FR-1613
  it("gives a deleted definition to the bar", () => {
    const props = open(EffectsScreen, { show: rig() });
    props.ctx = { ...props.ctx, effectMoved: { from: "Chase", to: null } };
    flushSync();
    inBarOnly("confirm", /“Chase” was deleted/);
  });

  // @req US-899, FR-1613
  it("confirms a controls page added to Live", () => {
    open(EffectsScreen, { show: rig() });
    press(must(document.querySelector('article[aria-label="Wash chase"] button.title')));
    press(must(all("button").find((b) => text(b).startsWith("Add controls to Live"))));
    flushSync();
    expect(messages.current).toMatchObject({ kind: "confirm" });
    expect(messages.current?.text).toContain("Live");
    expect(text(document.body)).not.toContain("Added a page to Live");
  });

  // @req US-899, FR-1613
  it("says in the bar, without a window, that + Effect needs a definition", () => {
    open(EffectsScreen, { show: show({ effects: { definitions: [], instances: [] } }) });
    press(named("button", "+ Effect"));
    expect(document.querySelector('[role="menu"][aria-label="Definitions"]')).toBeNull();
    expect(document.querySelector('[role="dialog"]')).toBeNull();
    expect(messages.current).toMatchObject({ kind: "hint" });
    expect(messages.current?.text).toContain("No definition yet");
  });

  // @req US-899, US-901, FR-1613, FR-1616, FR-1619
  it.each([
    ["wide", EffectsScreen],
    ["phone", PhoneEffects],
  ] as const)("draws no warning band on the %s Effects view", (size, screen) => {
    open(screen, {
      show: rig({
        refused_effects: ["Effect “Broken” refused"],
        flashing_effects: ["Wash chase"],
      }),
      layout: size,
    });
    expect(text(document.body)).not.toContain("Effect “Broken” refused");
    expect(all('p[role="alert"]')).toHaveLength(0);
    // The flash warning beside the effect stays (FR-838).
    expect(all('[role="alert"]').map(text).join()).toMatch(/seizure|flash/i);
  });
});

class FakeSocket {
  static last: FakeSocket;
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  constructor(public url: string) {
    FakeSocket.last = this;
  }
  sent: unknown[] = [];
  send(data: string) {
    this.sent.push(JSON.parse(data));
  }
  close() {}
  get(message: unknown) {
    this.onmessage?.({ data: JSON.stringify(message) });
  }
}

async function settle(ms = 100) {
  flushSync();
  await vi.advanceTimersByTimeAsync(ms);
  flushSync();
}

let seq = 0;
async function receive(message: object) {
  FakeSocket.last.get(message);
  await settle();
}
const serverState = (patch: Partial<State> = {}) =>
  receive({ type: "State", run: 1, seq: ++seq, state: show({ fixtures: [], ...patch }) });

/** The whole app in a window of this size, connected and with a state. */
async function app(width = 1440, height = 900, patch: Partial<State> = {}) {
  vi.useFakeTimers();
  vi.stubGlobal("WebSocket", FakeSocket);
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  );
  vi.stubGlobal("innerWidth", width);
  vi.stubGlobal("innerHeight", height);
  mounted.push(mount(App, { target: document.body }));
  flushSync();
  window.dispatchEvent(new Event("resize"));
  FakeSocket.last.onopen?.();
  seq = 0;
  await serverState(patch);
}
const bar = () =>
  must(document.querySelector<HTMLElement>('[role="region"][aria-label="Messages"]'));
/** No band of the old kind anywhere outside the bar. */
const noBand = () =>
  expect(
    all(".shell .notice, .shell .toast, .shell p.error").filter((e) => !bar().contains(e)),
  ).toEqual([]);

describe("the masters while editing Live", () => {
  const masters = '[role="group"][aria-label="Masters"]';
  const strip = () => {
    const group = must(document.querySelector(`main ${masters}`));
    expect(all(masters)).toEqual([group]);
    expect(group.querySelector('[aria-label="Grand master"]')).toBeTruthy();
    expect(group.querySelector('[aria-label="Scene"]')).toBeTruthy();
    expect(button("Freeze", group)).toBeTruthy();
    expect(button("Blackout", group)).toBeTruthy();
    expect(text(group)).toContain("Stop all");
    expect(group.querySelector('[aria-label^="Tap the show tempo"]')).toBeTruthy();
    expect(group.querySelector('[aria-label="Speed master"]')).toBeTruthy();
    expect(text(group)).not.toMatch(/flash all/i);
  };

  const edit = async () => {
    await app(1440, 900, { layouts: [layout(2)] });
    strip();
    click("Page 2");
    strip();
    button("Hold to edit this page").dispatchEvent(new Event("pointerdown", { bubbles: true }));
    await settle(700);
    expect(document.querySelector(`main ${masters}`)).toBeNull();
  };

  // @req US-902, FR-1621
  it("keeps grand master, Freeze and Blackout working in the top bar during edit", async () => {
    await edit();
    const top = must(document.querySelector(`header ${masters}`));
    expect(all(masters)).toEqual([top]);
    expect(all("button", top).map(text).sort()).toEqual(["Blackout", "Freeze"]);
    expect(all("input, select", top)).toHaveLength(1);
    change(must(top.querySelector<HTMLInputElement>('[aria-label="Grand master"]')), "42");
    await settle();
    click("Freeze", top);
    click("Blackout", top);
    await settle();
    expect(FakeSocket.last.sent).toEqual(
      expect.arrayContaining([
        { type: "SetGrandMaster", level: 42 },
        { type: "SetFreeze", active: true },
        { type: "SetBlackout", active: true },
      ]),
    );
  });

  // @req US-902, FR-1621
  it("restores the full strip with Scene, Stop all, Tap and Speed on Done", async () => {
    await edit();
    click("Done");
    await settle();
    strip();
  });
});

describe("the shell", () => {
  // @req US-899, FR-1613
  it("has the one bar on every wide screen, outside the content", async () => {
    await app();
    for (const name of ["Live", "Setup", "Channels", "Signal flow", "Effects"]) {
      press(named('nav[aria-label="Screens"] button', name));
      await settle();
      expect(all('[role="region"][aria-label="Messages"]')).toHaveLength(1);
      expect(must(document.querySelector("main")).contains(bar())).toBe(false);
    }
  });

  // @req US-899, FR-1613, FR-1614
  it("shows a refused action in the bar, again when it is refused again", async () => {
    await app();
    for (let i = 0; i < 2; i++) {
      await receive({ type: "Error", message: "The address is taken." });
      expect(messages.current).toMatchObject({ kind: "error", text: "The address is taken." });
      expect(text(bar())).toContain("The address is taken.");
      noBand();
      messages.press();
      flushSync();
      expect(messages.current).toBeNull();
    }
  });

  // @req US-899, FR-1613
  it("shows the lost master role as a hint", async () => {
    await app();
    await receive({ type: "Master", master: true, fallback_in_ms: null });
    await receive({ type: "Master", master: false, fallback_in_ms: null });
    expect(messages.current?.kind).toBe("hint");
    expect(text(bar())).toContain("lost the master role");
    noBand();
  });

  // @req US-899, FR-1613
  it("shows the notes from opening a project as a hint", async () => {
    await app(1440, 900, { load_messages: ["Left out: old timeline."] });
    expect(messages.current).toMatchObject({ kind: "hint" });
    expect(text(bar())).toContain("Left out: old timeline.");
    noBand();
  });

  // @req US-899, FR-1615
  it("shows State saved in the bar", async () => {
    await app();
    const save: Control = {
      name: "B",
      kind: "Button",
      x: 1,
      y: 1,
      w: 1,
      h: 1,
      press: [{ type: "SaveState" }],
    };
    operateButton(save, show(), [], true, () => {});
    flushSync();
    expect(messages.current).toMatchObject({ kind: "confirm", text: "State saved" });
    expect(text(bar())).toContain("State saved");
    noBand();
  });

  // @req US-899, FR-1616
  it("shows a lost connection in the bar until it is back", async () => {
    await app();
    FakeSocket.last.onclose?.();
    await settle();
    expect(messages.current).toMatchObject({ kind: "state", emergency: true });
    expect(text(bar())).toContain("Connection to the server lost");
    noBand();
    await settle(1000);
    FakeSocket.last.onopen?.();
    await serverState();
    expect(text(bar())).not.toContain("Connection to the server lost");
  });

  // @req US-899, FR-1616, FR-1618
  it("counts down to the fallback look in the bar with one history entry", async () => {
    await app();
    await receive({ type: "Master", master: false, fallback_in_ms: 9000 });
    expect(text(bar())).toMatch(/fallback look in 9 s/);
    const entries = messages.history.active.length + messages.history.earlier.length;
    await settle(3000);
    expect(text(bar())).toMatch(/fallback look in [56] s/);
    expect(messages.history.active.length + messages.history.earlier.length).toBe(entries);
    noBand();
  });

  // @req US-899, FR-1616
  it("shows universes without a node, refused and flashing effects on any screen", async () => {
    await app(1440, 900, {
      fixtures: [{ ...fixture(1, "Par 1", ["Intensity"], 1), universe: 3 }],
      universes: [{ universe: 3, route: null, values: [], set_channels: [] }],
      refused_effects: ["Effect “Broken” refused"],
      flashing_effects: ["Strobe"],
    });
    const shown = [...messages.signs, messages.current].map((m) => m?.text).join(" ");
    expect(shown).toContain("3");
    expect(shown).toContain("Broken");
    expect(shown).toContain("Strobe");
    noBand();
  });
});

describe("the shell on the phone", () => {
  const history = () => document.querySelector('[role="dialog"][aria-label="History"]');
  const moreMessages = async () => {
    click("Menu");
    await settle();
    press(must(all("main button").find((b) => text(b).startsWith("Messages"))));
    await settle();
  };

  // @req US-901, FR-1619
  it("puts the bar above the masters bar on an upright phone", async () => {
    await app(390, 844, { blackout: true });
    const masters = must(document.querySelector('[aria-label="Masters"]'));
    expect(bar().compareDocumentPosition(masters) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(bar().hasAttribute("hidden")).toBe(false);
  });

  // @req US-901, FR-1619
  it.each([
    ["upright", 390, 844],
    ["sideways", 800, 360],
  ])("opens the history from More › Messages %s", async (_, width, height) => {
    await app(width, height);
    messages.hint("Earlier");
    messages.press();
    await moreMessages();
    expect(history()).not.toBeNull();
    expect(text(history())).toContain("Earlier");
  });

  // @req US-901, FR-1619
  it("keeps the bar with its message on a phone held sideways", async () => {
    await app(800, 360, { blackout: true });
    expect(document.querySelector(".shell.tabs-top")).not.toBeNull();
    expect(bar().hasAttribute("hidden")).toBe(false);
    expect(text(bar())).toContain("Blackout");
  });

  // @req US-901, FR-1619
  it("lists Messages in More, and it opens what the bar's History shows", () => {
    mounted.push(mount(PhoneMore, { target: document.body, props: { open: () => {} } }));
    mounted.push(mount(MessageBar, { target: document.body, props: { layout: "phone" } }));
    flushSync();
    expect(all("button").some((b) => text(b).startsWith("Messages"))).toBe(true);
  });
});

describe("while the connection is down", () => {
  const lost = async () => {
    FakeSocket.last.onclose?.();
    await settle();
  };
  const confirmations = () =>
    [messages.current, ...messages.history.earlier].filter((m) => m?.kind === "confirm");

  // @req US-899, FR-1615
  it("does not say that a layout was added", async () => {
    await app();
    await lost();
    press(named("main button", "+ New layout"));
    await settle();
    expect(confirmations()).toEqual([]);
  });

  // @req US-899, FR-1615
  it("does not say that the state was saved", async () => {
    const desk = layout();
    must(desk.pages[0]).controls = [
      {
        name: "Keep",
        kind: "Button",
        x: 1,
        y: 1,
        w: 1,
        h: 1,
        press: [{ type: "SaveState" }],
      },
    ];
    await app(1440, 900, { layouts: [desk] });
    await lost();
    const save = must(
      all("main button").find((b) => text(b).startsWith("Save state")),
    ) as HTMLElement;
    save.dispatchEvent(new Event("pointerdown", { bubbles: true }));
    save.dispatchEvent(new Event("pointerup", { bubbles: true }));
    press(save);
    await settle();
    expect(confirmations()).toEqual([]);
  });
});

describe("Escape, the lost master role and a sheet", () => {
  const history = () => document.querySelector('[role="dialog"][aria-label="History"]');

  // @req US-900, FR-1618
  it("closes only the history when a dialog is open below it", () => {
    mounted.push(mount(MessageBar, { target: document.body, props: { layout: "wide" } }));
    open(EffectsScreen, { show: effects([make()]) });
    click("More for Chase");
    press(named('[role="menuitem"]', "Rename"));
    const dialog = () => document.querySelector('[role="dialog"][aria-label="Rename definition"]');
    expect(dialog()).not.toBeNull();
    messages.openHistory();
    flushSync();
    must(document.activeElement).dispatchEvent(
      new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }),
    );
    flushSync();
    expect(history()).toBeNull();
    expect(dialog()).not.toBeNull();
  });

  // @req US-899, FR-1613
  it("withdraws the lost master hint when the device is master again", async () => {
    await app();
    await receive({ type: "Master", master: true, fallback_in_ms: null });
    await receive({ type: "Master", master: false, fallback_in_ms: null });
    expect(messages.current?.text).toContain("lost the master role");
    await receive({ type: "Master", master: true, fallback_in_ms: null });
    expect(text(bar())).not.toContain("lost the master role");
  });

  // @req US-899, US-901, FR-1619
  it("shows a Blackout that starts while a sheet is open on the phone", async () => {
    await app(390, 844, { fixtures: [fixture(1, "Par 1", ["Intensity"], 1)] });
    click("Setup");
    await settle();
    press(must(all("main button").find((b) => text(b).includes("Par 1"))));
    await settle();
    const sheet = () => document.querySelector('.phonesheet[role="dialog"]');
    expect(sheet()).not.toBeNull();
    await serverState({ fixtures: [fixture(1, "Par 1", ["Intensity"], 1)], blackout: true });
    expect(sheet()).not.toBeNull();
    expect(bar().hasAttribute("hidden")).toBe(false);
    expect(text(bar())).toContain("Blackout");
  });
});

describe("import as a copy", () => {
  // @req US-899, FR-1615
  it("confirms a project imported as a copy", () => {
    const sent: unknown[] = [];
    mounted.push(
      mount(Projects, {
        target: document.body,
        props: {
          show: show(),
          projects: {
            active: "Show",
            switch_fade_ms: 3000,
            projects: [{ name: "Gala", stored: true, file: "Gala.dmxstudio.json", newer: null }],
          } as never,
          send: (m: unknown) => sent.push(m),
        },
      }),
    );
    flushSync();
    click("Import file");
    press(named("form button", "Import"));
    expect(sent).toContainEqual(expect.objectContaining({ type: "ImportProject" }));
    expect(messages.current).toMatchObject({ kind: "confirm" });
    expect(messages.current?.text).toMatch(/Gala.*(added|imported)/);
  });
});

describe("no message band outside the bar", () => {
  const sources = (
    import.meta as unknown as {
      glob: (path: string, options: object) => Record<string, string>;
    }
  ).glob("../src/**/*.svelte", { query: "?raw", import: "default", eager: true });

  /**
   * What keeps its place: field and row errors and warnings, questions, running
   * tasks, Locate, network and MIDI waiting, counts and the status of a view bar.
   */
  const STAYS = [
    "App.svelte span.sub",
    "ControlPages.svelte span",
    "Locate.svelte div.locate",
    "MasterDevice.svelte p.error",
    "MidiLinks.svelte p.error",
    "MidiLinks.svelte span.waiting",
    "Palettes.svelte p.problem",
    "Projects.svelte p.problem",
    "Settings.svelte span.warning",
    "Settings.svelte div.callout",
    "SignalFlowByControl.svelte span.count",
    "SignalFlowByFixture.svelte span.count",
    "SignalFlowConnections.svelte p.warning",
    "ControlPages.svelte div.confirm",
    "Palettes.svelte div.ask",
    "components/Confirm.svelte div.box",
    "components/ColourEditor.svelte p.problem",
    "components/ControlProperties.svelte p.warnline",
    "components/SceneBlock.svelte span.status",
    "effects/DefinitionEditor.svelte p.flash",
    "effects/DefinitionEditor.svelte p.refused",
    "effects/DefinitionEditor.svelte p.hint",
    "effects/DefinitionEditor.svelte span.sr",
    "effects/DefinitionEditor.svelte span.warn",
    "effects/EffectsTree.svelte div.fx-row",
    "effects/InstanceRow.svelte span.error",
    "effects/InstanceRow.svelte span.warn",
    "effects/StepHeader.svelte span.error",
    "phone/PhoneEffects.svelte span.warn",
    "phone/PhoneSetup.svelte div.banner",
    "phone/PhoneSetup.svelte span.warn",
    "screens/SetupScreen.svelte p.error",
    "screens/SetupScreen.svelte div.moving",
    "screens/SetupScreen.svelte div.callout",
    "screens/settings/NetworkSettings.svelte div.callout",
    "screens/setup/AddressView.svelte p.warning",
    "screens/setup/PatchTree.svelte small",
    "screens/setup/PropertyPanel.svelte div.warn",
    "screens/setup/PropertyPanel.svelte p.problem",
    "screens/setup/PropertyPanel.svelte div.callout",
  ];

  /** "file tag.class" of every element that announces itself or is styled as a message. */
  function places(file: string, source: string): string[] {
    const found =
      /role="(?:alert|status|alertdialog)"|class=(?:"|\{\[")(?:[^"]* )?(?:notice|toast|error|warning|warn|told|problem|refused)[" ]/g;
    return [...source.matchAll(found)].map((match) => {
      const start = source.slice(0, match.index).search(/<[a-zA-Z][^<]*$/);
      const element = source.slice(start, start + 200);
      const tag = /^<([\w.-]+)/.exec(element)?.[1] ?? "?";
      const name = /\sclass=(?:"|\{\[")([\w-]+)/.exec(element)?.[1];
      return `${file} ${tag}${name ? `.${name}` : ""}`;
    });
  }

  // @req US-899, US-901, FR-1613, FR-1619
  it("has in all screens only the messages that stay in their place", () => {
    const files = Object.entries(sources).filter(([path]) => !path.endsWith("MessageBar.svelte"));
    expect(files.length).toBeGreaterThan(40);
    const unexpected = files
      .flatMap(([path, source]) => places(path.replace("../src/", ""), source))
      .filter((place) => !STAYS.includes(place));
    expect([...new Set(unexpected)]).toEqual([]);
  });
});

describe("compact navigation", () => {
  const page = () =>
    must(document.querySelector<HTMLSelectElement>('select[aria-label="Live pages"]'));
  const select = (el: HTMLSelectElement, value: string) => {
    el.value = must([...el.options].find((o) => text(o).startsWith(value))).value;
    el.dispatchEvent(new Event("change", { bubbles: true }));
    flushSync();
  };

  // @req US-911, FR-1633
  it.each([390, 1440])(
    "uses named icons for the same five destinations at %i px",
    async (width) => {
      await app(width);
      const nav = must(document.querySelector("nav"));
      for (const label of ["Live", "Channels", "Setup", "Signal flow", "Effects"]) {
        expect(button(label, nav).querySelector("svg"), label).not.toBeNull();
      }
    },
  );

  // @req US-911, FR-1634
  it("chooses a Live page directly and returns to it after Channels", async () => {
    await app(390, 844, { layouts: [layout(2)] });
    click("Live");
    select(page(), "Page 2");
    expect(document.querySelector('[aria-label="Previous page"]')).toBeNull();
    expect(document.querySelector('[aria-label="Next page"]')).toBeNull();
    click("Channels");
    click("Live");
    click("Live");
    expect(text(page().selectedOptions[0])).toBe("Page 2");
  });

  // @req US-911, FR-1634
  it("recalls, saves the changed scene and stores a new scene from phone Live", async () => {
    await app(390, 844, { layouts: [layout()], current_scene: "Intro", scene_modified: true });
    const scene = must(document.querySelector('[aria-label="Scene"]'));
    click("Save", scene);
    click("Save as new", scene);
    select(must(scene.querySelector("select")), "Chorus");
    expect(FakeSocket.last.sent).toEqual(
      expect.arrayContaining([
        { type: "SaveCurrentScene", include: [] },
        { type: "SaveSceneAsNew" },
        { type: "RecallScene", name: "Chorus" },
      ]),
    );
  });

  // @req US-911, FR-1635
  it("hides controls independently after five idle seconds and recalls all three", async () => {
    await app(390, 844);
    click("Menu");
    const mode = (name: string) =>
      must(document.querySelector<HTMLSelectElement>(`select[aria-label="${name}"]`));
    expect(button("Stop all effects")).toBeTruthy();
    expect(document.querySelector('[aria-label^="Tap the show tempo"]')).not.toBeNull();
    select(mode("Freeze"), "Auto");
    select(mode("Blackout"), "Hidden");
    click("Live");
    const controls = () =>
      all('[aria-label="Masters"] [aria-label]').map((e) => e.getAttribute("aria-label"));
    await settle(4900);
    expect(controls()).toContain("Freeze");
    expect(controls()).not.toContain("Blackout");
    await settle(101);
    expect(controls()).not.toContain("Freeze");
    click("Show all controls");
    expect(controls()).toEqual(expect.arrayContaining(["Blackout", "Freeze", "Grand master"]));
  });

  // @req US-911, FR-1635
  it("remembers individual control settings across reload without changing the output", async () => {
    await app(390, 844);
    click("Menu");
    const mode = (name: string) =>
      must(document.querySelector<HTMLSelectElement>(`select[aria-label="${name}"]`));
    const sent = FakeSocket.last.sent.slice();
    select(mode("Grand master"), "Auto");
    select(mode("Freeze"), "Hidden");
    click("Live");
    await settle(5100);
    expect(document.querySelector('input[aria-label="Grand master"]')).toBeNull();
    expect(document.querySelector('button[aria-label="Freeze"]')).toBeNull();
    expect(button("Blackout")).toBeTruthy();
    click("Show all controls");
    expect(FakeSocket.last.sent.filter((m) => (m as { type: string }).type !== "Ping")).toEqual(
      sent,
    );
    await unmount(must(mounted.pop()));
    await app(390, 844);
    click("Menu");
    expect(text(mode("Grand master").selectedOptions[0])).toMatch(/^Auto/);
    expect(text(mode("Freeze").selectedOptions[0])).toBe("Hidden");
    expect(text(mode("Blackout").selectedOptions[0])).toBe("Always");
  });

  // @req US-911, FR-1635, FR-1636
  it.each(["Blackout", "Freeze"])("warns about %s even with its button hidden", async (name) => {
    await app(390, 844);
    click("Menu");
    select(
      must(document.querySelector<HTMLSelectElement>(`select[aria-label="${name}"]`)),
      "Hidden",
    );
    click("Live");
    await serverState(name === "Blackout" ? { blackout: true } : { frozen: true });
    expect(bar().hasAttribute("hidden")).toBe(false);
    expect(text(bar())).toContain(name);
    expect(document.querySelector(`button[aria-label="${name}"][aria-pressed]`)).toBeNull();
  });

  // @req US-911, FR-1636
  it("opens notification history independently of a passive master indicator", async () => {
    await app(390, 844);
    await receive({ type: "Master", master: true, fallback_in_ms: null });
    messages.hint("Patched successfully");
    flushSync();
    expect(bar().hasAttribute("hidden")).toBe(true);
    expect(
      document.querySelector('[role="img"][aria-label="This device is the master device"]'),
    ).not.toBeNull();
    click("Notifications");
    expect(text(document.querySelector('[role="dialog"][aria-label="History"]'))).toContain(
      "Patched successfully",
    );
    expect(
      document.querySelector('button[aria-label="This device is the master device"]'),
    ).toBeNull();
  });
});

// @req US-911, FR-1636
it("marks new hints received in the same millisecond as reading history", async () => {
  await app(390, 844);
  click("Notifications");
  click("Notifications");
  const bell = () => button("Notifications").classList.contains("unread");
  expect(bell()).toBe(false);
  messages.hint("A second cue");
  flushSync();
  expect(bell()).toBe(true);
  click("Notifications");
  expect(bell()).toBe(false);
});

// @req US-911, FR-1633
it.each([390, 1440])(
  "marks only the selected destination after navigation at %i px",
  async (width) => {
    await app(width);
    const nav = must(document.querySelector("nav"));
    for (const screen of ["Channels", "Signal flow", "Effects", "Setup", "Live"]) {
      click(screen, nav);
      await settle();
      expect(all('[aria-current="page"]', nav)).toEqual([button(screen, nav)]);
    }
  },
);
