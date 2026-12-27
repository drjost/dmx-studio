// @vitest-environment node
// The editor, lit state and label of buttons with action lists (NEED-079).
import { render } from "svelte/server";
import { describe, expect, it } from "vitest";
import ButtonActions from "../src/components/ButtonActions.svelte";
import ControlProperties from "../src/components/ControlProperties.svelte";
import PhoneControl from "../src/phone/PhoneControl.svelte";
import { toActions } from "../src/lib/actions";
import {
  ACTION_KINDS,
  addAction,
  changeAction,
  listsChange,
  moveAction,
  removeAction,
  setLatch,
} from "../src/lib/buttonactions";
import { buttonState, pressMessages, releaseMessages } from "../src/lib/controls";
import { sendOf, setSend } from "../src/lib/linking";
import { dropItem, labelOf, updateControl } from "../src/lib/pages";
import type { Action } from "../src/protocol/Action";
import type { Control } from "../src/protocol/Control";
import type { Layout } from "../src/protocol/Layout";
import type { Link } from "../src/protocol/Link";
import type { State } from "../src/protocol/State";
import { show } from "./fixtures/show";

const effects = {
  definitions: [],
  instances: ["Strobe", "Wave"].map((name) => ({ name, definition: "Saw" })),
} as unknown as State["effects"];

const rig = (patch: Partial<State> = {}): State =>
  show({
    effects,
    grand_master: 100,
    show_tempo: 100,
    palettes: ["Warm", "Cold"].map((name) => ({ name, colours: [] })),
    session: { columns: [{ name: "Pars" }] } as unknown as State["session"],
    ...patch,
  });

const button = (more: Partial<Control> = {}): Control => ({
  name: "Cue",
  kind: "Button",
  x: 1,
  y: 1,
  w: 1,
  h: 1,
  ...more,
});

const layoutOf = (control: Control): Layout => ({
  name: "Desk",
  columns: 8,
  rows: 6,
  pages: [{ name: "Show", controls: [control] }],
});

const chorus: Action = { type: "RecallScene", name: "Chorus" };
const strobeOn: Action = { type: "StartEffect", name: "Strobe" };
const strobeOff: Action = { type: "StopEffect", name: "Strobe" };

const edited = (control: Control, next: Control): Control =>
  updateControl(layoutOf(control), 0, 0, listsChange(next)).layout.pages[0]?.controls[0] as Control;

describe("editing the lists", () => {
  // @req US-642, FR-1070
  it("adds, changes, removes and moves actions, also between the sections", () => {
    let c = addAction(button(), "press", chorus);
    c = addAction(c, "press", strobeOff);
    c = addAction(c, "press", strobeOn);
    c = moveAction(c, { section: "press", index: 2 }, { section: "press", index: 0 });
    expect(c.press).toEqual([strobeOn, chorus, strobeOff]);
    c = moveAction(c, { section: "press", index: 2 }, { section: "release", index: 0 });
    expect(c.press).toEqual([strobeOn, chorus]);
    expect(c.release).toEqual([strobeOff]);
    c = changeAction(c, "press", 1, { type: "RecallScene", name: "Verse" });
    c = removeAction(c, "press", 0);
    expect(c.press).toEqual([{ type: "RecallScene", name: "Verse" }]);
  });

  // @req US-642, FR-1070
  it("writes the lists in place of targets and one behaviour", () => {
    const old = button({ behaviour: "Toggle", targets: [{ type: "Effect", name: "Strobe" }] });
    const next = edited(old, addAction(old, "press", chorus));
    expect(next).toEqual(button({ latch: true, press: [strobeOn, chorus], release: [strobeOff] }));
    expect(next.behaviour).toBeUndefined();
    const empty = edited(next, removeAction(removeAction(next, "release", 0), "press", 0));
    expect(edited(empty, removeAction(empty, "press", 0)).press).toBeUndefined();
  });

  // @req US-642, FR-1070, FR-1053
  it("fills the release list of a new Latch button with what Toggle did", () => {
    const c = setLatch(button({ press: [strobeOn] }), true);
    expect(c).toMatchObject({ latch: true, release: [strobeOff] });
    expect(setLatch(c, false).latch).toBeFalsy();
    const own = setLatch(button({ press: [strobeOn], release: [chorus] }), true);
    expect(own.release).toEqual([chorus]);
  });

  // @req US-642, FR-1070, FR-1054
  it("keeps send amounts of channels as levels", () => {
    const link: Link = { type: "Channel", universe: 1, channel: 9 };
    const flash = (level: number): Action => ({
      type: "FlashChannel",
      universe: 1,
      channel: 9,
      level,
    });
    const c = button({ press: [flash(60)] });
    expect(sendOf(c, link)).toBe(60);
    const full = updateControl(layoutOf(c), 0, 0, { sends: setSend(c, link, 100).sends });
    expect(full.layout.pages[0]?.controls[0]?.press).toEqual([flash(100)]);
  });

  // @req US-642, FR-1070, FR-1054
  it("gives a group linked to a button a Flash action", () => {
    const c = button({ press: [chorus] });
    const front: Link = { type: "Group", name: "Front" };
    const next = updateControl(layoutOf(c), 0, 0, {
      targets: [{ type: "Scene", name: "Chorus" }, front],
    }).layout.pages[0]?.controls[0];
    expect(next?.press).toEqual([chorus, { type: "FlashGroup", group: "Front" }]);
  });
});

// What the editor of one behaviour could set, and drops and links still write.
const OLD: [string, Partial<Control>][] = [
  ["Go: scene", { behaviour: "Go", targets: [{ type: "Scene", name: "Chorus" }] }],
  [
    "Go: effect and scene",
    {
      behaviour: "Go",
      targets: [
        { type: "Effect", name: "Strobe" },
        { type: "Scene", name: "Chorus" },
      ],
    },
  ],
  [
    "Go: functions",
    {
      behaviour: "Go",
      targets: (["NextScene", "ReleaseAllChannels", "StopAllEffects"] as const).map((f): Link => ({
        type: "Function",
        function: f,
      })),
    },
  ],
  [
    "Go: blackout and freeze",
    { behaviour: "Go", targets: [{ type: "Blackout" }, { type: "Freeze" }] },
  ],
  [
    "Go: session",
    {
      behaviour: "Go",
      targets: [
        { type: "Row", scene: "Chorus" },
        { type: "Clip", column: "Pars", scene: "Chorus" },
        { type: "StopColumn", column: "Pars" },
      ],
    },
  ],
  ["Toggle: effect", { behaviour: "Toggle", targets: [{ type: "Effect", name: "Strobe" }] }],
  ["Toggle: blackout", { behaviour: "Toggle", targets: [{ type: "Blackout" }] }],
  [
    "Flash: scene, group, fixture, effect",
    {
      behaviour: "Flash",
      targets: [
        { type: "Scene", name: "Chorus" },
        { type: "Group", name: "Front" },
        { type: "Fixture", fixture: 1 },
        { type: "Effect", name: "Strobe" },
      ],
    },
  ],
  [
    "Flash: channel with a send amount",
    {
      behaviour: "Flash",
      targets: [{ type: "Channel", universe: 1, channel: 9 }],
      sends: [{ target: "channel:1.9", amount: 60 }],
    },
  ],
  [
    "Flash: fixtures",
    {
      behaviour: "Flash",
      targets: [{ type: "Flash", target: { type: "Fixtures", fixtures: [2, 1] } }],
    },
  ],
  [
    "Palette: fade",
    {
      behaviour: "Palette",
      targets: [{ type: "MasterPalette", palette: "Cold", change: { fade: true, fade_ms: 2000 } }],
    },
  ],
];

describe("nothing the old editor set is lost", () => {
  // @req US-642, FR-1070, FR-1054
  it.each(OLD)("%s can be built from the action picker", (_, old) => {
    const want = toActions(button(old));
    const context = { show: rig(), layout: layoutOf(button()), control: button() };
    let built = button();
    for (const section of ["press", "release"] as const) {
      for (const action of want[section] ?? []) {
        const kind = ACTION_KINDS[action.type];
        const start = kind.make(context);
        expect(start, action.type).not.toBeNull();
        // Every value of the action has a field that sets it.
        let now = start as Action;
        for (const field of kind.fields) {
          if (field.when && !field.when(action)) continue;
          if (field.input === "number") now = field.set(now, field.get(action));
          else if (field.input === "choice") now = field.set(now, field.get(action), context);
          else now = field.set(now, field.get(action));
        }
        expect(now).toEqual(action);
        built = addAction(built, section, now);
      }
    }
    if (want.latch) built = setLatch(built, true);
    expect(built.press).toEqual(want.press);
    expect(built.release).toEqual(want.release);
    expect(!!built.latch).toBe(!!want.latch);
  });

  // @req US-642, FR-1054
  it("still makes colour buttons of a palette and keeps them", () => {
    const layout = dropItem(layoutOf(button()), 0, 1, 1, { type: "Palette", name: "Warm" });
    expect(layout.layout.pages[0]?.controls[0]?.targets).toEqual([
      { type: "Palette", palette: "Warm" },
    ]);
  });
});

describe("lit state", () => {
  const lit = (more: Partial<Control>, state = rig(), held = false) =>
    buttonState(button(more), state, held);

  // @req US-641, FR-1068
  it("follows the first press action that has a state", () => {
    const press: Action[] = [{ type: "TapTempo" }, strobeOn, chorus];
    expect(lit({ press }, rig({ current_scene: "Chorus" }))).toBe("Go");
    expect(lit({ press }, rig({ running_effects: ["Strobe"] }))).toBe("Running");
    expect(lit({ press: [chorus, strobeOn] }, rig({ current_scene: "Chorus" }))).toBe("Active");
    expect(lit({ press: [{ type: "Blackout", mode: "Toggle" }] }, rig({ blackout: true }))).toBe(
      "Active",
    );
    expect(lit({ press: [{ type: "Freeze", mode: "On" }] }, rig({ frozen: true }))).toBe("Active");
    expect(
      lit(
        {
          press: [{ type: "MasterPalette", palette: "Cold", change: { fade: false, fade_ms: 0 } }],
        },
        rig({ master_palette: "Cold" }),
      ),
    ).toBe("Active");
    const target: Link = { type: "Channel", universe: 1, channel: 7 };
    const set: Action = { type: "SetChannel", target, level: 40 };
    expect(lit({ press: [set] }, rig({ channel_values: [{ target, level: 40 }] }))).toBe("Active");
    expect(lit({ press: [set] }, rig({ channel_values: [{ target, level: 10 }] }))).toBe("Go");
  });

  // @req US-641, FR-1068
  it("is lit while held where no action has a state", () => {
    expect(lit({ press: [{ type: "TapTempo" }] })).toBe("Go");
    expect(lit({ press: [{ type: "TapTempo" }] }, rig(), true)).toBe("Active");
    expect(lit({ press: [{ type: "FlashScene", name: "Chorus" }] }, rig(), true)).toBe("Flashing");
  });

  // @req US-641, FR-1068, FR-1053
  it("is lit while a Latch button is on", () => {
    const more: Partial<Control> = { latch: true, press: [chorus], release: [strobeOff] };
    expect(lit(more, rig({ current_scene: "Chorus" }))).toBe("Off");
    expect(lit(more, rig({ control_levels: [{ control: "Cue", level: 100 }] }))).toBe("Active");
    // Nothing keeps that it is on: the state of its action tells.
    const same: Action[] = [{ type: "Blackout", mode: "Toggle" }];
    expect(lit({ latch: true, press: same, release: same }, rig({ blackout: true }))).toBe(
      "Active",
    );
  });
});

describe("label", () => {
  // @req US-642, FR-1073
  it("names the first press target and counts the other actions", () => {
    const three = button({ press: [chorus, strobeOn], release: [strobeOff] });
    expect(labelOf(three, rig())).toBe("Chorus +2");
    expect(labelOf({ ...three, label: "Go!" }, rig())).toBe("Go!");
    expect(labelOf(button({ press: [chorus] }), rig())).toBe("Chorus");
    expect(labelOf(button({ press: [{ type: "TapTempo" }] }), rig())).toBe("Tap tempo");
    // The hold of a Switch input is no action the operator counts.
    expect(labelOf(button({ press: [{ type: "FlashSwitch" }, chorus] }), rig())).toBe("Chorus");
    expect(labelOf(button(), rig())).toBe("Button");
  });
});

describe("the properties and the phone", () => {
  const cue = button({ press: [chorus, { type: "StartEffect", name: "Gone" }] });
  const props = {
    layout: layoutOf(cue),
    page: 0,
    index: 0,
    show: rig(),
    selection: [],
    send: () => {},
    onedit: () => {},
    oncopy: () => {},
    onclose: () => {},
  };

  // @req US-642, FR-1070, FR-1074
  it("shows Latch, Press and Release with the actions and marks a missing target", () => {
    const html = render(ControlProperties, { props }).body;
    for (const text of [
      "Latch",
      "Press",
      "Release",
      "Recall scene",
      "Start effect",
      "Add action",
    ]) {
      expect(html).toContain(text);
    }
    expect(html.indexOf("Latch")).toBeLessThan(html.indexOf("Recall scene"));
    expect(html).toContain("Gone (missing)");
    expect(html).not.toContain("How it behaves");
  });

  // @req US-642, FR-1070
  it("offers the fields of every kind of action", () => {
    const context = { show: rig(), layout: layoutOf(button()), control: button() };
    const all = Object.values(ACTION_KINDS).flatMap((k) => k.make(context) ?? []);
    const html = render(ButtonActions, {
      props: {
        control: button({ press: all }),
        layout: context.layout,
        show: rig(),
        onchange() {},
      },
    }).body;
    for (const kind of Object.values(ACTION_KINDS)) expect(html).toContain(kind.name);
  });

  // @req US-641, US-642, FR-1072
  it("runs and shows the button on the phone and offers no editing", () => {
    const html = render(PhoneControl, {
      props: { control: cue, show: rig(), selection: [], send: () => {} },
    }).body;
    expect(html).toContain("Chorus +1");
    expect(html).not.toContain("Add action");
    expect(pressMessages(cue, rig(), [])).toEqual([{ type: "RecallScene", name: "Chorus" }]);
    expect(releaseMessages(cue, rig(), [])).toEqual([]);
  });
});
