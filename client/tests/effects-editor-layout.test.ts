// The definition editor as it is used: the bottom of the page, the short list
// of steps, the scrolling step columns and folded steps (US-500, US-503).
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { flushSync, mount, unmount } from "svelte";
import DefinitionEditor from "../src/effects/DefinitionEditor.svelte";
import editorRaw from "../src/effects/DefinitionEditor.svelte?raw";
import {
  MAX_STEPS,
  addStep,
  moveStep,
  newDefinition,
  removeStep,
  setSource,
} from "../src/lib/effects";
import { foldedSteps, moveFolded, storeFolded } from "../src/lib/stepfold";
import type { ScreenContext } from "../src/screens/context";
import type { EffectDefinition } from "../src/protocol/EffectDefinition";
import type { EffectPreviewReport } from "../src/protocol/EffectPreviewReport";

/** The value, which the test expects to be there. */
function need<T>(value: T | null | undefined): T {
  expect(value).toBeTruthy();
  return value as T;
}

/** A Clock that feeds the phase of a Wave. */
function chase(): EffectDefinition {
  let d = addStep(addStep(newDefinition("Chase"), "Clock"), "Wave");
  d = setSource(d, 1, "phase", "Phase");
  return d;
}

const send = vi.fn();
let view: Record<string, unknown> | undefined;

function show(definition: EffectDefinition, report?: Partial<EffectPreviewReport>) {
  if (view) void unmount(view);
  document.body.innerHTML = "";
  const ctx = {
    show: { groups: [], effects: { definitions: [definition], instances: [] } },
    send,
    connected: true,
    effectPreview: report && {
      definition: definition.name,
      lanes: ["Value"],
      values: [[128]],
      writes: [],
      ...report,
    },
  } as unknown as ScreenContext;
  view = mount(DefinitionEditor, {
    target: document.body,
    props: { ctx, definition, values: {}, setValue: () => {}, openInstance: () => {} },
  });
  flushSync();
}

const find = <T extends Element = HTMLElement>(selector: string) =>
  document.body.querySelector<T & HTMLElement>(selector);
const button = (name: string, within: ParentNode = document.body) =>
  [...within.querySelectorAll("button")].find(
    (b) => (b.getAttribute("aria-label") ?? b.textContent?.trim()) === name,
  );
function click(element: Element | null | undefined) {
  need(element).dispatchEvent(new MouseEvent("click", { bubbles: true }));
  flushSync();
}
const list = () => find('[role="dialog"][aria-label="Add step"]');
const sentSteps = () =>
  send.mock.calls
    .map(([m]) => m as { type: string; definition?: EffectDefinition })
    .filter((m) => m.type === "SetEffectDefinition")
    .map((m) => need(m.definition?.steps).map((s) => s.kind));

beforeEach(() => {
  localStorage.clear();
  send.mockClear();
});
afterEach(() => {
  if (view) void unmount(view);
  view = undefined;
});

describe("the bottom of the definition editor", () => {
  // @req FR-999
  it("has test sliders and live values but no preview picture", () => {
    show(chase(), {});
    expect(find('[aria-label="Test preview"]')).toBeNull();
    expect(document.body.textContent).not.toContain("6 movers");
    expect(document.body.textContent).not.toContain("preview below");
    expect(find('[aria-label="Test value for Value"]')).toBeTruthy();
    expect(document.body.textContent).toContain("F1 128");
    expect(send).toHaveBeenCalledWith({
      type: "WatchEffect",
      preview: { definition: "Chase", inputs: {} },
    });
  });

  // @req FR-838
  it("keeps the flash warning, above the columns", () => {
    show(chase(), { flashing: true });
    const warning = find('[role="alert"]');
    expect(warning?.textContent).toContain("photosensitive");
    const board = need(find(".board"));
    expect(
      need(warning).compareDocumentPosition(board) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
  });

  // @req FR-1000
  it("has no catalogue of steps under the lanes, and keeps Where used", () => {
    show(chase());
    expect(find('[aria-label="Add step"]')).toBeNull();
    expect(find('[aria-label="Search steps"]')).toBeNull();
    expect(find('[aria-label="Where used"]')).toBeTruthy();
  });
});

describe("the short list of steps", () => {
  // @req FR-1000
  it("opens at the button with the search focused and the names by group", () => {
    show(chase());
    click(button("+ Add step"));
    const names = need(list()).textContent ?? "";
    for (const group of ["Make", "Change", "Distribute", "Time", "Script"]) {
      expect(names).toContain(group);
    }
    expect(document.activeElement).toBe(find('[aria-label="Search steps"]'));
    // Names only: no cards and no formulas.
    expect(names).not.toContain("The language");
  });

  // @req FR-1000
  it("filters by the search, adds with one click and closes", () => {
    show(chase());
    click(button("+ Add step"));
    const search = need(find<HTMLInputElement>('[aria-label="Search steps"]'));
    search.value = "shap";
    search.dispatchEvent(new Event("input", { bubbles: true }));
    flushSync();
    expect(button("Wave", need(list()))).toBeUndefined();
    click(button("Shape", need(list())));
    expect(sentSteps()).toEqual([["Clock", "Wave", "Shape"]]);
    expect(list()).toBeNull();
  });

  // @req FR-1000
  it("closes on Escape and on a click outside", () => {
    show(chase());
    click(button("+ Add step"));
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    flushSync();
    expect(list()).toBeNull();
    click(button("+ Add step"));
    // A click on another menu button is outside too.
    need(find('[aria-label^="Source of"]')).dispatchEvent(
      new MouseEvent("pointerdown", { bubbles: true }),
    );
    flushSync();
    expect(list()).toBeNull();
  });

  // @req FR-1000
  it("adds nothing to a full effect", () => {
    let d = newDefinition("Long");
    for (let k = 0; k < MAX_STEPS; k++) d = addStep(d, "Value");
    show(d);
    click(button("+ Add step"));
    expect(need(button("Wave", need(list()))).disabled).toBe(true);
  });

  // @req FR-1000
  it("opens the full library from its link and from Step library", () => {
    show(chase());
    click(button("+ Add step"));
    click(button("Step library…", need(list())));
    expect(list()).toBeNull();
    expect(need(find('[aria-label="Step library"]')).textContent).toContain("The language");
    show(chase());
    click(button("Step library"));
    expect(find('[aria-label="Step library"]')).toBeTruthy();
  });
});

describe("many steps", () => {
  // @req FR-1001
  it("scrolls the board, with the Input and Output columns in place", () => {
    expect(editorRaw).toMatch(/\.board \{[^}]*overflow-x: auto;/);
    expect(editorRaw).not.toContain("min-width: max-content");
    expect(editorRaw).toMatch(/:first-child\)[^{]*\{[^}]*position: sticky;[^}]*left: 0;/);
    expect(editorRaw).toMatch(/:last-child\)[^{]*\{[^}]*position: sticky;[^}]*right: 0;/);
  });
});

describe("a folded step", () => {
  const strip = () => find('[aria-label="Open step 2 Wave"]');

  // @req FR-1002
  it("is a narrow column with number, name and state, and opens again", () => {
    show(chase());
    click(button("Fold step 2 Wave"));
    expect(need(strip()).textContent).toContain("2");
    expect(need(strip()).textContent).toContain("Wave");
    expect(need(strip()).textContent).toContain("on");
    expect(button("Remove step 2")).toBeUndefined();
    expect(need(find<HTMLElement>(".board .grid")).style.gridTemplateColumns).toBe(
      "210px 220px 36px 210px",
    );
    // The lanes pass through; the chips of the settings are gone.
    const cells = [...document.querySelectorAll('[aria-label$=", step 2"]')];
    expect(cells.length).toBeGreaterThan(0);
    expect(cells.map((c) => c.textContent?.trim())).toEqual(cells.map(() => ""));
    expect(cells.some((c) => c.querySelector(".line"))).toBe(true);
    expect(cells.some((c) => c.querySelector(".pt"))).toBe(true);
    // Nothing is sent to the server: the fold stays on the device.
    expect(sentSteps()).toEqual([]);
    click(strip());
    expect(strip()).toBeNull();
    expect(button("Remove step 2")).toBeTruthy();
  });

  // @req FR-1002
  it("stays with its step when steps move, and goes with a deleted one", () => {
    const d = chase();
    show(d);
    click(button("Fold step 2 Wave"));
    show(moveStep(d, 1, 0));
    expect(find('[aria-label="Open step 1 Wave"]')).toBeTruthy();
    // The Wave is deleted; a new step that takes its number is open.
    show(removeStep(d, 1));
    show(addStep(removeStep(d, 1), "Wave"));
    expect(strip()).toBeNull();
  });

  // @req FR-1002
  it("keeps the choice per definition, over a rename", () => {
    storeFolded(localStorage, "Chase", [2]);
    expect(foldedSteps(localStorage, "Other")).toEqual([]);
    moveFolded(localStorage, "Chase", "Run");
    expect(foldedSteps(localStorage, "Run")).toEqual([2]);
    expect(foldedSteps(localStorage, "Chase")).toEqual([]);
    moveFolded(localStorage, "Run", null);
    expect(foldedSteps(localStorage, "Run")).toEqual([]);
  });
});
