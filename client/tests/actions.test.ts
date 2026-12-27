// Button actions: press and release lists (NEED-079, ADR-0125).
import { describe, expect, it } from "vitest";
import { asToggle, legacyView, toActions, withTargets } from "../src/lib/actions";
import {
  batched,
  buttonState,
  isHeld,
  operateButton,
  pressMessages,
  releaseMessages,
} from "../src/lib/controls";
import { subText } from "../src/lib/livecard";
import { midiFunctions, MidiRouter } from "../src/lib/midi";
import { onPageRequest, type PageRequest } from "../src/lib/navigate";
import { labelOf, removeTarget, renamePage, targetsOf, updateControl } from "../src/lib/pages";
import type { Action } from "../src/protocol/Action";
import type { ClientMessage } from "../src/protocol/ClientMessage";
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
  show({ effects, grand_master: 100, show_tempo: 100, ...patch });

const button = (more: Partial<Control>): Control => ({
  name: "Cue",
  kind: "Button",
  x: 1,
  y: 1,
  w: 1,
  h: 1,
  ...more,
});

const layoutOf = (...controls: Control[]): Layout => ({
  name: "Desk",
  columns: 8,
  rows: 6,
  pages: [
    { name: "Show", controls },
    { name: "Haze", controls: [] },
  ],
});

const press = (list: Action[], state = rig()) => pressMessages(button({ press: list }), state, []);

const chorus: Action = { type: "RecallScene", name: "Chorus" };
const strobeOn: Action = { type: "StartEffect", name: "Strobe" };
const strobeOff: Action = { type: "StopEffect", name: "Strobe" };

describe("press and release lists", () => {
  // @req US-641, FR-1050, FR-1054
  it("carries out the press actions in their order, as one batch", () => {
    const messages = press([
      chorus,
      strobeOn,
      { type: "SetChannel", target: { type: "Channel", universe: 1, channel: 7 }, level: 40 },
      { type: "Blackout", mode: "On" },
      { type: "Freeze", mode: "Off" },
      { type: "LaunchRow", scene: "Intro" },
      { type: "StopColumn", column: "Pars" },
      { type: "Function", function: "StopAllEffects" },
    ]);
    expect(messages).toEqual([
      { type: "RecallScene", name: "Chorus" },
      { type: "LaunchEffect", name: "Strobe" },
      { type: "SetChannelValue", target: { type: "Channel", universe: 1, channel: 7 }, level: 40 },
      { type: "SetBlackout", active: true },
      { type: "SetFreeze", active: false },
      { type: "LaunchRow", scene: "Intro" },
      { type: "StopColumn", column: "Pars" },
      { type: "StopAllEffects" },
    ]);
    expect(batched(messages)).toEqual([{ type: "Batch", messages }]);
    expect(batched(messages.slice(0, 1))).toEqual(messages.slice(0, 1));
    expect(batched([])).toEqual([]);
  });

  // @req US-641, FR-1051
  it("runs the release list when the button is let go", () => {
    const cue = button({ press: [strobeOn], release: [strobeOff] });
    expect(isHeld(cue)).toBe(true);
    expect(releaseMessages(cue, rig(), [])).toEqual([{ type: "ReleaseEffect", name: "Strobe" }]);
    expect(batched(releaseMessages(cue, rig(), []))[0]?.type).toBe("Batch");
    expect(isHeld(button({ press: [chorus] }))).toBe(false);
  });

  // @req US-641, FR-1052, FR-1056
  it("ends Flash actions on release, before the release list", () => {
    const cue = button({
      press: [
        { type: "FlashScene", name: "Chorus" },
        { type: "FlashChannel", universe: 1, channel: 7, level: 60 },
        { type: "FlashEffect", name: "Strobe" },
        { type: "FlashGroup", group: "Pars" },
      ],
      release: [chorus],
    });
    expect(pressMessages(cue, rig(), [])).toContainEqual({
      type: "SetChannel",
      universe: 1,
      channel: 7,
      value: 153,
      source: "Cue",
    });
    // The effect runs by now; the release still stops what the press started.
    expect(releaseMessages(cue, rig({ running_effects: ["Strobe"] }), [])).toEqual([
      { type: "ReleaseFlash", target: { type: "Scene", name: "Chorus" } },
      { type: "ReleaseChannel", universe: 1, channel: 7, source: "Cue" },
      { type: "ReleaseEffect", name: "Strobe" },
      { type: "ReleaseFlash", target: { type: "Fixtures", fixtures: [2, 1] } },
      { type: "RecallScene", name: "Chorus" },
    ]);
  });

  // @req US-642, FR-1053
  it("runs the release list of a Latch button on the next press", () => {
    const cue = button({ latch: true, press: [chorus], release: [strobeOff] });
    expect(isHeld(cue)).toBe(false);
    expect(pressMessages(cue, rig(), [])).toEqual([
      { type: "SetControlLevel", control: "Cue", level: 100 },
      { type: "RecallScene", name: "Chorus" },
    ]);
    const on = rig({ control_levels: [{ control: "Cue", level: 100 }] });
    expect(pressMessages(cue, on, [])).toEqual([
      { type: "SetControlLevel", control: "Cue", level: 0 },
      { type: "ReleaseEffect", name: "Strobe" },
    ]);
    expect(releaseMessages(cue, on, [])).toEqual([]);
    expect(buttonState(cue, on, false)).toBe("Active");
  });

  // @req US-642, FR-1053
  it("counts a Latch button that starts effects as on only while they run", () => {
    const cue = button({ latch: true, press: [strobeOn], release: [strobeOff] });
    expect(pressMessages(cue, rig(), [])).toEqual([{ type: "LaunchEffect", name: "Strobe" }]);
    const running = rig({ running_effects: ["Strobe"] });
    expect(pressMessages(cue, running, [])).toEqual([{ type: "ReleaseEffect", name: "Strobe" }]);
  });
});

describe("new actions", () => {
  // @req US-641, FR-1055, FR-1057, FR-1058, FR-1066
  it("sets channels, restarts and tunes effects and sets the grand master", () => {
    expect(
      press([
        { type: "RestartEffect", name: "Strobe" },
        { type: "EffectSpeed", name: "Strobe", level: 150 },
        { type: "EffectSize", name: "Strobe", level: 30 },
        { type: "ToggleEffect", name: "Wave" },
        { type: "GrandMaster", level: 50 },
      ]),
    ).toEqual([
      { type: "RestartEffect", name: "Strobe" },
      { type: "SetEffectRate", name: "Strobe", rate: "Speed", level: 150 },
      { type: "SetEffectRate", name: "Strobe", rate: "Size", level: 30 },
      { type: "LaunchEffect", name: "Wave" },
      { type: "SetGrandMaster", level: 50 },
    ]);
  });

  // @req US-641, FR-1059
  it("doubles, halves and sets the tempo within 40 to 240, one after another", () => {
    const bpm = (list: Action[]) =>
      press(list).map((m) => (m.type === "SetShowTempo" ? [m.bpm, m.beat_one] : m));
    expect(
      bpm([{ type: "SetTempo", bpm: 120 }, { type: "DoubleTempo" }, { type: "DoubleTempo" }]),
    ).toEqual([
      [120, false],
      [240, false],
      [240, false],
    ]);
    expect(bpm([{ type: "HalveTempo" }, { type: "HalveTempo" }])).toEqual([
      [50, false],
      [40, false],
    ]);
    expect(press([{ type: "TapTempo" }])[0]?.type).toBe("SetShowTempo");
  });

  // @req US-641, FR-1060, FR-1061
  it("overrides the fade time and asks for an instant recall", () => {
    expect(
      press([
        { type: "FadeTime", seconds: 1.5 },
        { type: "FadeTime" },
        { type: "NextRecallInstantly" },
      ]),
    ).toEqual([
      { type: "SetRecallFade", fade_ms: 1500 },
      { type: "SetRecallFade" },
      { type: "ToggleNextInstant" },
    ]);
  });

  // @req US-641, FR-1067
  it("steps through the palettes and wraps round", () => {
    const palettes = ["Warm", "Cold", "Festival"].map((name) => ({ name, colours: [] }));
    const state = rig({ palettes, master_palette: "Festival" });
    const to = (list: Action[]) =>
      press(list, state).map((m) => (m.type === "SwitchMasterPalette" ? m.palette : m.type));
    expect(to([{ type: "NextPalette" }])).toEqual(["Warm"]);
    expect(to([{ type: "PreviousPalette" }, { type: "PreviousPalette" }])).toEqual([
      "Cold",
      "Warm",
    ]);
  });

  // @req US-641, FR-1062
  it("asks this device for the page on press or release", () => {
    const asked: PageRequest[] = [];
    const stop = onPageRequest((p) => asked.push(p));
    const cue = button({
      press: [{ type: "GoToPage", page: "Haze" }],
      release: [{ type: "GoToPage" }],
    });
    const sent: ClientMessage[] = [];
    operateButton(cue, rig(), [], true, (m) => sent.push(m));
    operateButton(cue, rig(), [], false, (m) => sent.push(m));
    stop();
    expect(asked).toEqual([{ page: "Haze" }, {}]);
    expect(sent).toEqual([]);
  });

  // @req US-642, FR-1074
  it("skips an action on a deleted target and carries out the others", () => {
    expect(
      press([
        { type: "RecallScene", name: "Gone" },
        { type: "StartEffect", name: "Gone" },
        { type: "FlashGroup", group: "Gone" },
        { type: "MasterPalette", palette: "Gone", change: { fade: false, fade_ms: 0 } },
        chorus,
      ]),
    ).toEqual([{ type: "RecallScene", name: "Chorus" }]);
  });

  // @req US-642, FR-1074
  it("follows a renamed page", () => {
    const cue = button({ press: [{ type: "GoToPage", page: "Haze" }] });
    const renamed = renamePage(layoutOf(cue), 1, "Fog").layout;
    expect(renamed.pages[0]?.controls[0]?.press).toEqual([{ type: "GoToPage", page: "Fog" }]);
  });
});

describe("older buttons", () => {
  const scene: Link = { type: "Scene", name: "Chorus" };
  const strobe: Link = { type: "Effect", name: "Strobe" };

  // @req US-641, FR-1054
  it("reads targets and one behaviour as press and release lists", () => {
    expect(toActions(button({ targets: [scene, strobe] })).press).toEqual([chorus, strobeOn]);
    const toggle = toActions(button({ behaviour: "Toggle", targets: [strobe] }));
    expect(toggle).toMatchObject({ latch: true, press: [strobeOn], release: [strobeOff] });
    const flash = toActions(
      button({
        behaviour: "Flash",
        targets: [{ type: "Channel", universe: 1, channel: 9 }],
        sends: [{ target: "channel:1.9", amount: 60 }],
      }),
    );
    expect(flash.press).toEqual([
      { type: "FlashSwitch" },
      { type: "FlashChannel", universe: 1, channel: 9, level: 60 },
    ]);
  });

  // @req US-642, FR-1054
  it("shows the lists as targets and behaviour and keeps them on an edit", () => {
    const written = button({ latch: true, press: [chorus], release: [chorus] });
    expect(legacyView(written)).toEqual(button({ behaviour: "Toggle", targets: [scene] }));
    expect(targetsOf(written)).toEqual([scene]);
    expect(labelOf(written)).toBe("Chorus");
    expect(withTargets(written, [scene, strobe]).targets).toEqual([scene, strobe]);

    const layout = layoutOf(written);
    const go = updateControl(layout, 0, 0, { behaviour: "Go" }).layout.pages[0]?.controls[0];
    expect(go).toEqual(button({ behaviour: "Go", targets: [scene] }));
  });

  // @req US-642, FR-1054
  it("changes only the actions concerned where the lists say more", () => {
    const written = button({
      press: [chorus, { type: "GrandMaster", level: 50 }],
      release: [{ type: "GrandMaster", level: 100 }],
    });
    const added = updateControl(layoutOf(written), 0, 0, { targets: [scene, strobe] });
    expect(added.layout.pages[0]?.controls[0]?.press).toEqual([
      chorus,
      { type: "GrandMaster", level: 50 },
      strobeOn,
    ]);
    const removed = removeTarget(layoutOf(written), 0, 0, 0).layout.pages[0]?.controls[0];
    expect(removed?.press).toEqual([{ type: "GrandMaster", level: 50 }]);
    expect(removed?.release).toEqual(written.release);
    expect(subText(button({ press: [{ type: "TapTempo" }] }), rig())).toBe("Actions");
  });

  // @req US-642, FR-1053
  it("becomes a Latch button when a Switch input is linked to it", () => {
    const written = button({ press: [chorus] });
    expect(asToggle(written)).toMatchObject({ latch: true, release: [chorus] });
  });
});

describe("MIDI buttons", () => {
  // @req US-641, FR-1069
  it("runs the lists of the Live button it is linked to, on any page", () => {
    const cue = button({ press: [strobeOn], release: [strobeOff] });
    const state = rig({
      layouts: [layoutOf(cue)],
      midi_links: [
        {
          input: { device: "Pad", kind: "Note", channel: 1, number: 1 },
          link: { type: "Button", layout: "Desk", control: "Cue" },
        },
      ],
    });
    expect(midiFunctions(state)).toContainEqual({
      group: "Live buttons",
      label: "Strobe · Desk",
      link: { type: "Button", layout: "Desk", control: "Cue" },
    });
    const sent: ClientMessage[] = [];
    const router = new MidiRouter((m) => sent.push(m));
    router.update(state, []);
    router.receive("Pad", [0x90, 1, 127]);
    router.receive("Pad", [0x80, 1, 0]);
    expect(sent).toEqual([
      { type: "LaunchEffect", name: "Strobe" },
      { type: "Batch", messages: [{ type: "ReleaseEffect", name: "Strobe" }] },
    ]);
  });
});
