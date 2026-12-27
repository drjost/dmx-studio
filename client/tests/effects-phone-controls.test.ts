// The effects on a phone, the controls made from an instance, collapsed
// lanes kept in the definition and MIDI learn of the test sliders.
import { describe, expect, it } from "vitest";
import {
  addInput,
  makeControls,
  newDefinition,
  phoneRows,
  setCollapsed,
  testValue,
} from "../src/lib/effects";
import phoneRaw from "../src/phone/PhoneEffects.svelte?raw";
import { isLinked, subText } from "../src/lib/livecard";
import { MidiRouter } from "../src/lib/midi";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { Control } from "../src/protocol/Control";
import type { EffectDefinition } from "../src/protocol/EffectDefinition";
import type { Layout } from "../src/protocol/Layout";
import type { State } from "../src/protocol/State";

function ok<T>(result: { value: T } | { error: string }): T {
  if ("error" in result) throw new Error(result.error);
  return result.value;
}

function definition(): EffectDefinition {
  let d = newDefinition("Chase");
  d = ok(addInput(d, "Speed", { type: "Number", low: 0, high: 8 }));
  d = ok(addInput(d, "On", { type: "Switch" }));
  d.inputs.push({
    name: "Fixture",
    kind: { type: "Number", low: 0, high: 255 },
    default: 0,
    builtin: "Fixture",
  });
  return d;
}

function show(layouts: Layout[] = []): State {
  return {
    layouts,
    groups: [{ name: "Front", fixtures: [] }],
    running_effects: ["Glow"],
    effects: {
      definitions: [definition()],
      instances: [
        {
          name: "Glow",
          definition: "Chase",
          targets: [{ type: "Group", group: "Front" }],
          inputs: {
            Speed: { from: "Fixed", value: 2 },
            On: { from: "Control", control: "Somewhere" },
          },
        },
        { name: "Idle", definition: "Chase", targets: [{ type: "Group", group: "Front" }] },
      ],
    },
  } as unknown as State;
}

describe("the effects on a phone", () => {
  // @req FR-992
  it("has a row per instance with its name, its definition and whether it runs", () => {
    expect(phoneRows(show()).map((r) => [r.name, r.definition, r.on])).toEqual([
      ["Glow", "Chase", true],
      ["Idle", "Chase", false],
    ]);
    expect(phoneRows({} as State)).toEqual([]);
  });

  // @req FR-992
  it("counts a start or stop that waits for its beat", () => {
    const waiting = show();
    waiting.queued_effects = [
      { name: "Glow", start: false, beat: 4 },
      { name: "Idle", start: true, beat: 4 },
    ];
    expect(phoneRows(waiting).map((r) => [r.on, r.waiting])).toEqual([
      [false, "stops on the beat"],
      [true, "starts on the beat"],
    ]);
  });

  // @req FR-992
  it("starts, stops and stops all, and edits nothing", () => {
    for (const message of ["LaunchEffect", "ReleaseEffect", "StopAllEffects"]) {
      expect(phoneRaw).toContain(message);
    }
    expect(phoneRaw).not.toMatch(/<input|<select|SetEffect|MoveEffect|RemoveEffect/);
  });
});

describe("make controls", () => {
  const made = (messages: ClientMessage[]) => {
    const set = messages.find((m) => m.type === "SetLayout");
    if (set?.type !== "SetLayout") throw new Error("no layout");
    return set.layout;
  };

  // @req FR-824
  it("adds a Live page with a start and stop button and a linked fader per input", () => {
    const messages = makeControls(show(), "Glow");
    const layout = made(messages);
    expect(layout.pages).toHaveLength(1);
    const controls = layout.pages.flatMap((p) => p.controls);
    const button = controls[0] as Control;
    expect(button.kind).toBe("Button");
    expect(button.targets).toEqual([{ type: "Effect", name: "Glow" }]);
    const faders = controls.slice(1);
    expect(faders.map((c) => [c.kind, c.label])).toEqual([
      ["Fader", "Value"],
      ["Fader", "Speed"],
      ["Fader", "On"],
    ]);
    const instance = messages.find((m) => m.type === "SetEffectInstance");
    if (instance?.type !== "SetEffectInstance") throw new Error("no instance");
    expect(Object.values(instance.instance.inputs ?? {})).toEqual(
      faders.map((c) => ({ from: "Control", control: c.name })),
    );
    // Each fader starts where its input was.
    const levels = messages.flatMap((m) =>
      m.type === "SetControlLevel" ? [[m.control, m.level]] : [],
    );
    expect(levels).toEqual([
      [faders[0]?.name, 0],
      [faders[1]?.name, 25],
      [faders[2]?.name, 0],
    ]);
  });

  // @req FR-824
  it("keeps the pages there are and gives the new controls names of their own", () => {
    const first = made(makeControls(show(), "Glow"));
    const second = made(makeControls(show([first]), "Glow"));
    expect(second.name).toBe(first.name);
    expect(second.pages).toHaveLength(2);
    const names = second.pages.flatMap((p) => p.controls.map((c) => c.name));
    expect(new Set(names).size).toBe(names.length);
    expect(second.pages[0]?.name).not.toBe(second.pages[1]?.name);
  });

  // @req FR-824
  it("spreads many inputs over further pages of the 8 x 6 grid", () => {
    const many = show();
    let d = definition();
    for (let k = 0; k < 9; k++) d = ok(addInput(d, `In ${k}`, { type: "Dmx8" }));
    many.effects = { ...many.effects, definitions: [d] };
    const layout = made(makeControls(many, "Glow"));
    expect(layout.pages.length).toBeGreaterThan(1);
    for (const page of layout.pages) {
      for (const c of page.controls) {
        expect(c.x + c.w - 1).toBeLessThanOrEqual(8);
        expect(c.y + c.h - 1).toBeLessThanOrEqual(6);
      }
    }
    expect(layout.pages.flatMap((p) => p.controls)).toHaveLength(13);
  });
});

describe("collapsed lanes", () => {
  // @req FR-811
  it("is kept in the definition", () => {
    const d = definition();
    const collapsed = setCollapsed(d, true);
    expect(collapsed.collapsed).toBe(true);
    expect(setCollapsed(collapsed, false).collapsed).toBeUndefined();
  });
});

describe("MIDI learn of a test slider", () => {
  const linked = {
    midi_links: [
      {
        input: { device: "Desk", kind: "ControlChange", channel: 1, number: 7 },
        link: { type: "Blackout" },
      },
    ],
    scenes: [],
    groups: [],
    fixtures: [],
  } as unknown as State;

  // @req FR-825
  it("links the next moved control to the slider until the session ends", () => {
    const sent: ClientMessage[] = [];
    const router = new MidiRouter((m) => sent.push(m));
    router.update(linked, []);
    const values: number[] = [];
    router.learn("Speed", (share) => values.push(share));
    expect(router.learning).toBe("Speed");
    router.receive("Desk", [0xb0, 7, 127]);
    expect(router.learning).toBeNull();
    router.receive("Desk", [0xb0, 7, 0]);
    router.receive("Desk", [0xb0, 8, 127]);
    expect(values).toEqual([1, 0]);
    // While the slider holds the control it operates nothing of the show.
    expect(sent).toEqual([]);
    router.forget();
    router.receive("Desk", [0xb0, 7, 127]);
    expect(values).toEqual([1, 0]);
    expect(sent).toEqual([{ type: "SetBlackout", active: true }]);
  });

  // @req FR-825
  it("scales the position of the control onto the range of the input", () => {
    expect(testValue({ type: "Number", low: -1, high: 1 }, 0.5)).toBe(0);
    expect(testValue({ type: "Dmx8" }, 1)).toBe(255);
    expect(testValue({ type: "Switch" }, 0.4)).toBe(0);
    expect(testValue({ type: "Switch" }, 0.6)).toBe(1);
  });
});

describe("a made fader on the Live page", () => {
  // @req FR-824
  it("is linked to the input it feeds, so it can be moved", () => {
    const messages = makeControls(show(), "Glow");
    const layout = messages.flatMap((m) => (m.type === "SetLayout" ? [m.layout] : []));
    const instances = messages.flatMap((m) => (m.type === "SetEffectInstance" ? [m.instance] : []));
    const after = show(layout);
    after.effects = { ...after.effects, instances };
    const fader = layout[0]?.pages[0]?.controls.find((c) => c.label === "Speed") as Control;
    expect(isLinked(fader, after)).toBe(true);
    expect(subText(fader, after)).toBe("Glow · Speed");
    expect(isLinked(fader, show(layout))).toBe(false);
    expect(subText(fader, show(layout))).toBe("Not linked");
  });
});
