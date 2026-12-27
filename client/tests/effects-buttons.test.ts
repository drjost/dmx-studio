// A Live button feeds a Switch input of an effect instance.
import { describe, expect, it } from "vitest";
import { buttonState, pressMessages, releaseMessages } from "../src/lib/controls";
import {
  addInput,
  linkSwitch,
  newDefinition,
  switchInputs,
  unlinkSwitch,
} from "../src/lib/effects";
import { isLinked, subText } from "../src/lib/livecard";
import { buttonSub } from "../src/lib/phone";
import type { Behaviour } from "../src/protocol/Behaviour";
import type { Control } from "../src/protocol/Control";
import type { EffectDefinition } from "../src/protocol/EffectDefinition";
import type { State } from "../src/protocol/State";

function ok<T>(result: { value: T } | { error: string }): T {
  if ("error" in result) throw new Error(result.error);
  return result.value;
}

function definition(): EffectDefinition {
  let d = newDefinition("Gate");
  d = ok(addInput(d, "Speed", { type: "Number", low: 0, high: 8 }));
  return ok(addInput(d, "On", { type: "Switch" }));
}

function button(behaviour?: Behaviour): Control {
  return { name: "Hit", kind: "Button", x: 1, y: 1, w: 1, h: 1, behaviour };
}

function show(control: Control, input = "On", on: string[] = []): State {
  return {
    groups: [],
    scenes: [],
    layouts: [
      { name: "Live", columns: 8, rows: 6, pages: [{ name: "Show", controls: [control] }] },
    ],
    effects: {
      definitions: [definition()],
      instances: [
        {
          name: "Glow",
          definition: "Gate",
          targets: [{ type: "Group", group: "Front" }],
          inputs: input ? { [input]: { from: "Control", control: "Hit" } } : {},
        },
      ],
    },
    switched_on: on,
  } as unknown as State;
}

describe("a button on a Switch input", () => {
  // @req FR-846
  it("toggles the input on and off with the behaviour Toggle", () => {
    const b = button("Toggle");
    expect(pressMessages(b, show(b), [])).toEqual([
      { type: "SetControlLevel", control: "Hit", level: 100 },
    ]);
    expect(pressMessages(b, show(b, "On", ["Hit"]), [])).toEqual([
      { type: "SetControlLevel", control: "Hit", level: 0 },
    ]);
    expect(releaseMessages(b, show(b), [])).toEqual([]);
  });

  // @req FR-846
  it("holds the input while pressed with the behaviour Flash", () => {
    const b = button("Flash");
    const target = { type: "Control", control: "Hit" };
    expect(pressMessages(b, show(b), [])).toEqual([{ type: "PressFlash", target }]);
    expect(releaseMessages(b, show(b), [])).toEqual([{ type: "ReleaseFlash", target }]);
  });

  // @req FR-846
  it("lights while the input is on and names what it feeds", () => {
    const b = button("Toggle");
    expect(buttonState(b, show(b), false)).toBe("Off");
    expect(buttonState(b, show(b, "On", ["Hit"]), false)).toBe("Active");
    const f = button("Flash");
    expect(buttonState(f, show(f, "On", ["Hit"]), false)).toBe("Flashing");
    expect(isLinked(b, show(b))).toBe(true);
    expect(subText(b, show(b))).toBe("Glow · On");
    expect(buttonSub(b, show(b))).toBe("switch");
    // A button feeds only Switch inputs.
    expect(isLinked(b, show(b, "Speed"))).toBe(false);
    expect(pressMessages(b, show(b, "Speed"), [])).toEqual([]);
  });

  // @req FR-846
  it("offers the Switch inputs and links one, making a plain button a Toggle", () => {
    const b = button();
    const s = show(b, "");
    expect(switchInputs(s)).toEqual([{ instance: "Glow", input: "On" }]);
    const messages = linkSwitch(s, "Hit", "Glow", "On");
    const instance = messages.flatMap((m) => (m.type === "SetEffectInstance" ? [m.instance] : []));
    expect(instance[0]?.inputs?.On).toEqual({ from: "Control", control: "Hit" });
    const layouts = messages.flatMap((m) => (m.type === "SetLayout" ? [m.layout] : []));
    expect(layouts[0]?.pages[0]?.controls[0]?.behaviour).toBe("Toggle");
    const flash = button("Flash");
    expect(linkSwitch(show(flash, ""), "Hit", "Glow", "On").map((m) => m.type)).toEqual([
      "SetEffectInstance",
    ]);
    const unlinked = unlinkSwitch(show(b), "Glow", "On");
    expect(unlinked).toEqual([
      {
        type: "SetEffectInstance",
        instance: {
          name: "Glow",
          definition: "Gate",
          targets: [{ type: "Group", group: "Front" }],
          inputs: {},
        },
      },
    ]);
  });
});
