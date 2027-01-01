// The step library as a panel beside the definition (US-907, FR-1629).
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { STEPS } from "../src/lib/effects";
import type { EffectDefinition } from "../src/protocol/EffectDefinition";
import type { EffectStep } from "../src/protocol/EffectStep";
import { chase, flat, state } from "./fixtures/effectscreen";
import { all, button, click, must, text } from "./fixtures/dom";
import {
  bar,
  definitionButton,
  groups,
  nameOf,
  open,
  press,
  reset,
  stepPanel,
  tree,
  two,
  type,
} from "./fixtures/effectsview";
import type { ScreenContext } from "../src/screens/context";

beforeEach(reset);
afterEach(reset);

const GROUPS = ["Make", "Change", "Distribute", "Time", "Script", "Building a basic effect"];
const STEPS_OF: Record<string, string[]> = {
  Make: ["Clock", "Wave", "Steps", "Random", "Colour list", "Hue", "Shape", "Value"],
  Change: ["Map", "Range", "Curve", "Math", "Smooth", "Blend", "Limit", "Snap"],
  Distribute: ["Pattern", "Spread"],
  Time: ["Hold", "Delay", "Trigger", "Envelope"],
  Script: ["Script"],
};

const panel = () => must(stepPanel());
const toggle = (name: string) => button(name, bar());
/** Opens the definition Chase and its step library. */
function library(definition: EffectDefinition = chase, patch: Partial<ScreenContext> = {}) {
  const show = two({ effects: { definitions: [definition, flat], instances: [] } });
  const opened = open(show, patch);
  if (patch.panels === "drawer") click("Effects", bar());
  press(definitionButton("Chase"));
  click("Step library", bar());
  return opened;
}
/** The fold button of a branch of the panel. */
const branch = (name: string) =>
  must(
    all("button[aria-expanded]", panel()).find((b) =>
      [`Fold ${name}`, `Unfold ${name}`].includes(nameOf(b)),
    ),
  );
function unfold(...names: string[]) {
  for (const name of names) {
    if (branch(name).getAttribute("aria-expanded") === "false") press(branch(name));
  }
}
const step = (title: string) => button(title, panel());
const adds = () => all('button[aria-label^="Add "]', panel()).map(nameOf);
const search = (value: string) =>
  type(must(panel().querySelector<HTMLInputElement>('input[aria-label="Search steps"]')), value);
const saved = (sent: { type: string }[]) =>
  sent
    .filter((m) => m.type === "SetEffectDefinition")
    .map((m) => (m as unknown as { definition: EffectDefinition }).definition);

describe("the panel of the step library", () => {
  // @req US-907, FR-1629
  it("takes the place of Groups and fixtures and gives it back", () => {
    const show = two();
    open(show);
    press(definitionButton("Chase"));
    expect(groups()).not.toBeNull();
    expect(stepPanel()).toBeNull();
    expect(toggle("Step library").getAttribute("aria-pressed")).toBe("false");
    click("Step library", bar());
    expect(stepPanel()).not.toBeNull();
    expect(groups()).toBeNull();
    expect(toggle("Step library").getAttribute("aria-pressed")).toBe("true");
    expect(toggle("Groups and fixtures").getAttribute("aria-pressed")).toBe("false");
    click("Groups and fixtures", bar());
    expect(stepPanel()).toBeNull();
    expect(groups()).not.toBeNull();
    expect(toggle("Step library").getAttribute("aria-pressed")).toBe("false");
  });

  // @req US-907, FR-1629
  it("closes with its own toggle", () => {
    library();
    click("Step library", bar());
    expect(stepPanel()).toBeNull();
    expect(toggle("Step library").getAttribute("aria-pressed")).toBe("false");
  });

  // @req US-907, FR-1629
  it("shows only while a definition is open", () => {
    library();
    click("All effects", tree());
    expect(stepPanel()).toBeNull();
    expect(all("button", bar()).map(nameOf)).not.toContain("Step library");
  });

  // @req US-907, FR-1629
  it("opens over the workspace below the width of the side panels", () => {
    library(chase, { panels: "drawer" });
    expect(stepPanel()).not.toBeNull();
  });

  // @req US-907, FR-1629
  it("is a tree of the groups Make, Change, Distribute, Time, Script and recipes", () => {
    library();
    const branches = all("button[aria-expanded]", panel())
      .map((b) => /^(?:Fold|Unfold) (.*)$/.exec(nameOf(b))?.[1])
      .filter((n) => n !== undefined);
    expect(branches).toEqual(GROUPS);
    unfold(...GROUPS);
    const found: Record<string, string[]> = {};
    let group = "";
    for (const b of all("button", panel()).map(nameOf)) {
      const head = /^(?:Fold|Unfold) (.*)$/.exec(b)?.[1];
      if (head) group = head;
      else if (b.startsWith("Add ")) (found[group] ??= []).push(b.slice(4));
    }
    const sorted = (of: Record<string, string[]>) =>
      Object.fromEntries(Object.entries(of).map(([k, v]) => [k, [...v].sort()]));
    expect(sorted(found)).toEqual(sorted(STEPS_OF));
  });

  // @req US-907, FR-1629
  it("describes Wave when pressed: what, settings, lanes and what it writes", () => {
    library();
    unfold("Make");
    const what = "Turns a phase into a shape: sine, triangle, ramp up or down, square, pulse.";
    expect(text(panel())).not.toContain(what);
    press(step("Wave"));
    const shown = text(panel());
    expect(shown).toContain(what);
    for (const setting of ["Phase", "Shape", "Duty"]) expect(shown).toContain(setting);
    expect(shown).toContain("from a lane");
    expect(shown).toContain("←");
    expect(shown).toContain("+ Wave · Number 0–1");
  });

  // @req US-907, FR-1629
  it("says for every step what the window says today, without adding it", () => {
    const { sent } = library();
    unfold(...Object.keys(STEPS_OF));
    for (const info of Object.values(STEPS).filter((s) => s.group !== "Script")) {
      press(step(info.title));
      const shown = text(panel());
      expect(shown, info.title).toContain(info.what);
      expect(shown, info.title).toContain(info.result);
      for (const setting of info.settings) expect(shown, info.title).toContain(setting.label);
    }
    expect(saved(sent)).toEqual([]);
  });

  // @req US-907, FR-1629
  it("shows at Script its example and the formula language", () => {
    library();
    unfold("Script");
    press(step("Script"));
    const shown = text(panel());
    for (const words of [
      "One formula per lane. Reads lanes by name.",
      "0.5 + size * 0.25 * cos(phase * 2 * pi)",
      "one formula per lane",
      "The language",
      "Signs",
      "+ − * / % ^ ( )",
      "Compare",
      "< > <= >= == != give 1 or 0",
      "Choose",
      "if(condition, a, b): a when the condition is not 0",
      "Functions",
      "sin cos abs min max floor sqrt pow clamp noise",
      "Variables",
      "t beat i n value, plus every lane at this step by name",
      "Constant",
      "pi",
      "Result",
      "0–1 is mapped onto a DMX lane's range; a Number lane takes it as it is.",
      "Limits",
      "256 characters per formula, no loops, no memory between frames.",
    ]) {
      expect(shown).toContain(words);
    }
  });

  // @req US-907, FR-1629
  it("has all recipes in the branch Building a basic effect", () => {
    library();
    unfold("Building a basic effect");
    const shown = text(panel());
    for (const [name, chain] of [
      ["Colour chase", "Clock → Spread → Colour list"],
      ["Rainbow", "Clock → Spread → Hue"],
      ["Circle or ballyhoo", "Clock → Spread → Shape"],
      ["Dimmer chase", "Clock → Spread → Wave → Range"],
      ["Odd/even flip", "Clock → Wave (square) → Pattern → Math (multiply)"],
      ["Flicker", "Random → Smooth → Range"],
      ["Hit on a button", "Envelope (Trigger ← button) → Range"],
    ]) {
      expect(shown).toContain(name);
      expect(shown).toContain(chain);
    }
  });

  // @req US-907, FR-1629
  it("adds Wave with + as the last step before the Output and stays open", () => {
    const { sent } = library();
    unfold("Make");
    click("Add Wave", panel());
    expect(saved(sent).map((d) => (d.steps ?? []).map((s) => s.kind))).toEqual([
      ["Spread", "Wave"],
    ]);
    expect(saved(sent)[0]?.outputs).toEqual(chase.outputs);
    expect(stepPanel()).not.toBeNull();
  });

  // @req US-907, FR-1629
  it("shows only the steps whose name holds the search", () => {
    library();
    search("RA");
    expect(adds().sort()).toEqual(["Add Random", "Add Range"]);
    search("zzz");
    expect(adds()).toEqual([]);
  });

  // @req US-907, FR-1629
  it("is used with the keyboard: branches, steps and + take the focus", () => {
    library();
    unfold("Make");
    for (const control of [branch("Make"), step("Wave"), button("Add Wave", panel())]) {
      expect(control.tagName, nameOf(control)).toBe("BUTTON");
      expect((control as HTMLButtonElement).tabIndex).toBeGreaterThanOrEqual(0);
      (control as HTMLButtonElement).focus();
      expect(document.activeElement, nameOf(control)).toBe(control);
    }
    press(branch("Make"));
    expect(branch("Make").getAttribute("aria-expanded")).toBe("false");
    expect(adds()).not.toContain("Add Wave");
  });

  const full = (steps: number): EffectDefinition => ({
    ...flat,
    name: "Chase",
    steps: Array.from({ length: steps }, (_, k): EffectStep => ({
      id: k + 1,
      kind: "Value",
      writes: [{ lane: `Value ${k + 1}`, new: true }],
    })),
  });

  // @req US-907, FR-1629
  it("turns + off at 16 steps and says why", () => {
    const { sent } = library(full(16));
    unfold(...Object.keys(STEPS_OF));
    const plus = all('button[aria-label^="Add "]', panel()) as HTMLButtonElement[];
    expect(plus).toHaveLength(23);
    expect(plus.every((b) => b.disabled)).toBe(true);
    expect(text(panel())).toMatch(/16 steps; remove one/);
    click("Add Wave", panel());
    expect(saved(sent)).toEqual([]);
  });

  // @req US-907, FR-1629
  it("keeps + on with 15 steps, without that reason", () => {
    library(full(15));
    unfold("Make");
    expect((button("Add Wave", panel()) as HTMLButtonElement).disabled).toBe(false);
    expect(text(panel())).not.toContain("16 steps");
  });
});

describe("what the panel replaces", () => {
  // @req US-907, FR-1629
  it("has no window Step library and no + Add step, and the editor names the panel", () => {
    open(state([], {}));
    press(definitionButton("Chase"));
    const title = must(document.querySelector("h1"));
    const head = must(title.parentElement?.parentElement);
    expect(all("button").map(nameOf)).not.toContain("+ Add step");
    expect(all("button", head).map(nameOf)).not.toContain("Step library");
    const introduction = text(title.nextElementSibling);
    expect(introduction).toContain("Step library");
    expect(introduction).not.toContain("Add step");
    click("Step library", bar());
    expect(document.querySelector('[role="dialog"][aria-label="Step library"]')).toBeNull();
    expect(document.querySelector('[role="dialog"][aria-label="Add step"]')).toBeNull();
  });
});
