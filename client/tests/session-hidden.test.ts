// The Session page is hidden, its code stays (US-700, ADR-0137).
import { flushSync, mount, unmount, type Component } from "svelte";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import ButtonActions from "../src/components/ButtonActions.svelte";
import PhoneLive from "../src/phone/PhoneLive.svelte";
import LiveScreen from "../src/screens/LiveScreen.svelte";
import type { ScreenContext } from "../src/screens/context";
import { operateButton, pressMessages } from "../src/lib/controls";
import { functionName, midiFunctions, MidiRouter } from "../src/lib/midi";
import { requestPage } from "../src/lib/navigate";
import { phoneTempo, phoneSubtitle } from "../src/lib/phone";
import type { Action } from "../src/protocol/Action";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { Control } from "../src/protocol/Control";
import type { State } from "../src/protocol/State";
import { all, button, click, must, text } from "./fixtures/dom";
import { layout, show } from "./fixtures/show";
import { get } from "svelte/store";

let mounted: ReturnType<typeof mount> | undefined;

beforeEach(() => window.localStorage.clear());
afterEach(async () => {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = "";
});

const withSession = () =>
  show({
    layouts: [layout(2)],
    session: {
      quantise: "Bar",
      beat: 0,
      at_ms: 0,
      columns: [{ name: "Pars", group: true, playing: null, started_beat: null, queued: null }],
    },
  });

function open(screen: Component<{ ctx: ScreenContext }>, wide = true, state = withSession()) {
  const sent: ClientMessage[] = [];
  const ctx = {
    show: state,
    send: (m: ClientMessage) => sent.push(m),
    layout: wide ? "wide" : "phone",
    width: wide ? 1440 : 390,
    height: 900,
    panels: wide ? "side" : "sheet",
    selection: [],
    select: () => {},
    open: () => {},
    connected: true,
    section: undefined,
  } as unknown as ScreenContext;
  mounted = mount(screen, {
    target: document.body,
    props: { ctx, ...(!wide ? { picker: true } : {}) },
  });
  flushSync();
  return sent;
}

const tabs = () => all('[role="tab"], select[aria-label="Live pages"] option').map(text);
const change = (element: Element, value: string) => {
  (element as HTMLInputElement).value = value;
  element.dispatchEvent(new Event("change", { bubbles: true }));
  flushSync();
};

describe("no way to the Session page", () => {
  // @req US-700, FR-1260
  it("shows no Session tab in Live, also for a device that last showed it", () => {
    window.localStorage.setItem("dmx.viewbar.Live.tab", "session");
    open(LiveScreen);
    expect(tabs()).toEqual(["Show", "Page 2"]);
    expect(document.querySelector('[aria-label="Session"]')).toBeNull();
    expect(
      must(document.querySelector('[role="tab"][aria-selected="true"]')).textContent,
    ).toContain("Show");
  });

  // @req US-700, FR-1260
  it("shows no Session tab on the phone", () => {
    open(PhoneLive, false);
    expect(tabs()).toEqual(["Show", "Page 2"]);
  });

  // @req US-700, FR-1260, FR-1262
  it.each([
    ["wide", LiveScreen, true],
    ["phone", PhoneLive, false],
  ])("keeps the page when an old button asks for the Session page (%s)", (_, screen, wide) => {
    open(screen, wide);
    requestPage({});
    flushSync();
    expect(document.querySelector('[aria-label="Session"]')).toBeNull();
    expect(tabs()).toEqual(["Show", "Page 2"]);
  });
});

const sessionActions: Action[] = [
  { type: "LaunchClip", column: "Pars", scene: "Chorus" },
  { type: "LaunchRow", scene: "Chorus" },
  { type: "StopColumn", column: "Pars" },
  { type: "GoToPage" },
];

function actions(press: Action[]) {
  const changes: Control[] = [];
  const control: Control = { name: "Cue", kind: "Button", x: 1, y: 1, w: 1, h: 1, press };
  mounted = mount(ButtonActions, {
    target: document.body,
    props: {
      control,
      layout: layout(2),
      show: withSession(),
      onchange: (next: Control) => changes.push(next),
    },
  });
  flushSync();
  return { changes, control };
}

const offered = () => all('[aria-label="Add action to Press"] option').map(text);

describe("no Session targets offered", () => {
  // @req US-700, FR-1261
  it("offers no Session action to add", () => {
    actions([]);
    expect(offered()).toContain("Go to page");
    for (const name of ["Launch clip", "Launch row", "Stop column"]) {
      expect(offered()).not.toContain(name);
    }
    expect(all("optgroup").map((g) => g.getAttribute("label"))).not.toContain("Session");
  });

  // @req US-700, FR-1261
  it("offers only control pages to Go to page, and starts with one", () => {
    const { changes } = actions([{ type: "GoToPage", page: "Page 2" }]);
    const page = must(document.querySelector("li select"));
    expect(all("option", page).map(text)).toEqual(["Show", "Page 2"]);
    change(must(document.querySelector('[aria-label="Add action to Release"]')), "GoToPage");
    expect(must(changes[0]).release).toEqual([{ type: "GoToPage", page: "Show" }]);
  });

  // @req US-700, FR-1261
  it("offers no Session target to MIDI", () => {
    const links = midiFunctions(withSession()).map((f) => f.link.type);
    for (const type of ["Clip", "Row", "StopColumn"]) expect(links).not.toContain(type);
  });
});

describe("Session targets a show already holds", () => {
  // @req US-700, FR-1262, US-876, FR-1553
  it("lists them marked Session, without a choice and with Remove", () => {
    const { changes } = actions(sessionActions);
    const rows = all("li");
    expect(rows).toHaveLength(4);
    for (const row of rows) {
      expect(text(row.querySelector(".session-mark"))).toBe("Session");
      expect(row.querySelector("select")).toBeNull();
    }
    expect(rows.map(text).join()).toContain("Chorus");
    click("Remove Launch row Row Chorus");
    expect(must(changes[0]).press).toHaveLength(3);
  });

  // @req US-700, FR-1262
  it("carries them out as before", () => {
    const { control } = actions(sessionActions);
    expect(pressMessages(control, withSession(), [])).toEqual([
      { type: "Launch", column: "Pars", scene: "Chorus" },
      { type: "LaunchRow", scene: "Chorus" },
      { type: "StopColumn", column: "Pars" },
    ]);
  });

  // @req US-700, FR-1262
  it("marks a MIDI link to one Session", () => {
    const s = withSession();
    expect(functionName({ type: "Clip", column: "Pars", scene: "Chorus" }, s)).toBe(
      "Session clip Chorus · Pars",
    );
    expect(functionName({ type: "Row", scene: "Chorus" }, s)).toBe("Session row Chorus");
    expect(functionName({ type: "StopColumn", column: "Pars" }, s)).toBe("Session stop Pars");
  });
});

describe("tempo and launch without the Session bar", () => {
  // @req US-700, FR-1263
  it("sets tempo, taps and sets the launch quantisation from the menu of Live", () => {
    const sent = open(LiveScreen);
    click("More actions");
    click("Tempo and launch");
    const dialog = must(document.querySelector('[role="dialog"][aria-label="Tempo and launch"]'));
    change(must(dialog.querySelector('[aria-label="Tempo in beats per minute"]')), "96");
    change(must(dialog.querySelector('[aria-label="Launch quantisation"]')), "Beat");
    button("Tap", dialog).click();
    button("Tap", dialog).click();
    flushSync();
    expect(sent.slice(0, 2)).toEqual([
      { type: "SetShowTempo", bpm: 96, beat_one: false },
      { type: "SetQuantise", quantise: "Beat" },
    ]);
    expect(sent.slice(2).every((m) => m.type === "SetShowTempo")).toBe(true);
    expect(sent.length).toBeGreaterThan(2);
    click("Close tempo and launch");
    expect(document.querySelector('[role="dialog"][aria-label="Tempo and launch"]')).toBeNull();
  });

  // @req US-700, FR-1090, FR-444
  it("sets tempo, taps and sets the launch quantisation on the phone too", () => {
    const sent = open(PhoneLive, false);
    click("Tempo and launch");
    const group = must(document.querySelector('[role="group"][aria-label="Tempo and launch"]'));
    change(must(group.querySelector('[aria-label="Tempo in beats per minute"]')), "96");
    change(must(group.querySelector('[aria-label="Launch quantisation"]')), "Beat");
    button("Tap", group).click();
    flushSync();
    expect(sent.slice(0, 2)).toEqual([
      { type: "SetShowTempo", bpm: 96, beat_one: false },
      { type: "SetQuantise", quantise: "Beat" },
    ]);
    click("Close");
    expect(document.querySelector('[aria-label="Tempo and launch"][role="group"]')).toBeNull();
  });
});

describe("an action that goes to the Session page", () => {
  const cue: Control = {
    name: "Cue",
    kind: "Button",
    x: 3,
    y: 1,
    w: 1,
    h: 1,
    press: [{ type: "GoToPage" }, { type: "TapTempo" }],
  };
  const selected = () =>
    text(document.querySelector('[role="tab"][aria-selected="true"]')) || get(phoneSubtitle);
  const byFinger = (state: State, send: (m: ClientMessage) => void) =>
    operateButton(cue, state, [], true, send);
  const byMidi = (state: State, send: (m: ClientMessage) => void) => {
    const desk = must(state.layouts[0]);
    const router = new MidiRouter(send);
    router.update(
      {
        ...state,
        layouts: [{ ...desk, pages: [{ name: "Show", controls: [cue] }] }],
        midi_links: [
          {
            input: { device: "pad", kind: "Note", channel: 1, number: 41 },
            link: { type: "Button", layout: desk.name, control: cue.name },
          },
        ],
      },
      [],
    );
    router.receive("pad", [0x90, 41, 100]);
  };

  // @req US-876, FR-1553
  it.each([
    ["wide, pressed", LiveScreen, true, byFinger],
    ["phone, pressed", PhoneLive, false, byFinger],
    ["wide, by MIDI", LiveScreen, true, byMidi],
    ["phone, by MIDI", PhoneLive, false, byMidi],
  ])("keeps the shown page and carries out the other actions (%s)", (_, screen, wide, press) => {
    open(screen, wide);
    if (wide) click("Page 2");
    else {
      const picker = must(
        document.querySelector<HTMLSelectElement>('select[aria-label="Live pages"]'),
      );
      picker.selectedIndex = 1;
      picker.dispatchEvent(new Event("change", { bubbles: true }));
      flushSync();
    }
    const sent: ClientMessage[] = [];

    press(withSession(), (m) => sent.push(m));
    flushSync();

    expect(selected()).toContain("Page 2");
    expect(sent).toHaveLength(1);
    expect(sent).toMatchObject([{ type: "SetShowTempo" }]);
  });
});

describe("tempo and launch on the phone", () => {
  // @req US-876, FR-1552
  it("has the button Tempo beside Palettes", () => {
    open(PhoneLive, false);
    const palettes = button("Palettes");
    const tempo = must(palettes.nextElementSibling);
    expect(text(tempo)).toBe("Tempo");
    expect(tempo.getAttribute("aria-label")).toBe("Tempo and launch");
    expect(tempo.getAttribute("aria-haspopup")).toBe("dialog");
  });

  // @req US-876, FR-1552
  it("gives bar and beat only to a Status display placed on the page", () => {
    open(PhoneLive, false);
    expect(get(phoneTempo)).toBeNull();
  });

  // @req US-876, FR-1552, FR-913
  it("gives bar and beat of a placed Status display", () => {
    const desk = layout(1);
    must(desk.pages[0]).controls.push({ name: "Now", kind: "Status", x: 3, y: 1, w: 2, h: 2 });
    open(PhoneLive, false, { ...withSession(), layouts: [desk] });
    expect(get(phoneTempo)).toMatchObject({ beats: expect.any(Number) as number });
  });
});
