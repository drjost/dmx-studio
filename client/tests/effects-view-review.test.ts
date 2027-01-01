// What the review of the effects view found: the library delete question,
// quick "+" presses, the two right panels, and a new definition whose answer
// is late, hidden or out of view (US-905, US-906, US-907).
import { flushSync, tick } from "svelte";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import type { EffectDefinition } from "../src/protocol/EffectDefinition";
import type { EffectStep } from "../src/protocol/EffectStep";
import { messages } from "../src/lib/messages.svelte";
import { chase, flat } from "./fixtures/effectscreen";
import { all, button, click, must, text } from "./fixtures/dom";
import {
  bar,
  close,
  definitionButton,
  groups,
  heading,
  nameOf,
  open,
  press,
  reset,
  stepPanel,
  tree,
  two,
  type,
} from "./fixtures/effectsview";

beforeEach(reset);
afterEach(reset);

const LIBRARY = ["Chase", "Rainbow", "Zoom"];
const project = (...definitions: EffectDefinition[]) =>
  two({
    effects: { definitions, instances: must(two().effects).instances },
  });
const with_ = (...more: EffectDefinition[]) => project(chase, flat, ...more);
const named = (name: string): EffectDefinition => ({ ...flat, name });
const refusal = (at = 1) => ({ lastError: { message: "something was refused", at } });
const filter = () =>
  must(bar().querySelector<HTMLInputElement>('input[aria-label="Filter effects"]'));
const confirmed = (name: string) =>
  [messages.current, ...messages.history.earlier].some(
    (m) => m?.kind === "confirm" && m.text.includes(`“${name}” added`),
  );

const branch = () => must(tree().querySelector<HTMLElement>('[aria-label="Library"]:not(button)'));
const follows = (a: Element, b: Element) =>
  Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);
function askDelete(name: string) {
  press(button(`More for ${name} in the library`, tree()));
  press(must(all('[role="menuitem"]', tree()).find((i) => text(i) === "Delete")));
}

describe("the delete question of the library", () => {
  // @req US-905, FR-1625
  it("stands as an alert directly below its definition, with the focus on Keep", async () => {
    open(two(), { effectLibrary: LIBRARY });
    askDelete("Chase");
    await tick();
    const alert = must(branch().querySelector('[role="alert"]'));
    expect(text(alert)).toContain("Delete “Chase” from the library?");
    expect(follows(button("Add Chase from the library", branch()), alert)).toBe(true);
    expect(follows(alert, button("Add Rainbow from the library", branch()))).toBe(true);
    expect(document.activeElement).toBe(button("Keep", alert));
  });

  // @req US-905, FR-1625
  it("gives the focus back to its definition after Keep", async () => {
    open(two(), { effectLibrary: LIBRARY });
    askDelete("Chase");
    await tick();
    const keep = button("Keep", branch());
    keep.focus();
    press(keep);
    await tick();
    expect([
      button("Add Chase from the library", branch()),
      button("More for Chase in the library", branch()),
    ]).toContain(document.activeElement);
  });

  // @req US-905, FR-1625
  it("keeps the focus in the tree after the definition is deleted", async () => {
    const { receive } = open(two(), { effectLibrary: LIBRARY });
    askDelete("Chase");
    await tick();
    const yes = button("Delete from library", branch());
    yes.focus();
    press(yes);
    receive({ effectLibrary: ["Rainbow", "Zoom"] });
    await tick();
    expect(tree().contains(document.activeElement)).toBe(true);
  });

  // @req US-905, FR-1625
  it("does not call the library empty before the answer has come", () => {
    const { receive } = open(two());
    expect(text(branch())).not.toContain("The library is empty");
    receive({ effectLibrary: [] });
    expect(text(branch())).toContain("The library is empty");
  });
});

const panel = () => must(stepPanel());
const toggle = (name: string) => button(name, bar());
function openLibrary(definition: EffectDefinition = chase) {
  const opened = open(project(definition, flat));
  press(definitionButton("Chase"));
  click("Step library", bar());
  return opened;
}
const add = (title: string) => click(`Add ${title}`, panel());
const saved = (sent: { type: string }[]) =>
  sent
    .filter((m) => m.type === "SetEffectDefinition")
    .map((m) => (m as unknown as { definition: EffectDefinition }).definition);
const kinds = (d: EffectDefinition | undefined) => (d?.steps ?? []).map((s) => s.kind);
const valueSteps = (count: number): EffectDefinition => ({
  ...flat,
  name: "Chase",
  steps: Array.from({ length: count }, (_, k): EffectStep => ({
    id: k + 1,
    kind: "Value",
    writes: [{ lane: `Value ${k + 1}`, new: true }],
  })),
});

describe("steps added before the server answers", () => {
  // @req US-907, FR-1629
  it("sends both steps of two quick presses, each with its own number and lane", () => {
    const { sent } = openLibrary();
    add("Wave");
    add("Wave");
    const last = saved(sent).at(-1);
    expect(kinds(last)).toEqual(["Spread", "Wave", "Wave"]);
    const steps = must(last?.steps);
    expect(new Set(steps.map((s) => s.id)).size).toBe(3);
    expect(new Set(steps.flatMap((s) => s.writes.map((w) => w.lane))).size).toBe(3);
  });

  // @req US-907, FR-1629
  it("keeps the step still on its way when the first one is answered", () => {
    const { sent, receive } = openLibrary();
    add("Wave");
    const first = must(saved(sent).at(-1));
    add("Range");
    receive({ show: project(first, flat) });
    add("Hold");
    expect(kinds(saved(sent).at(-1))).toEqual(["Spread", "Wave", "Range", "Hold"]);
  });

  // @req US-907, FR-1629
  it("starts from the server's definition once it has answered", () => {
    const { sent, receive } = openLibrary();
    add("Wave");
    receive({ show: project(must(saved(sent).at(-1)), flat) });
    // Another edit takes the added step away again.
    receive({ show: project(chase, flat) });
    add("Range");
    expect(kinds(saved(sent).at(-1))).toEqual(["Spread", "Range"]);
  });

  // @req US-907, FR-1629
  it("counts the steps on their way to the limit of 16", () => {
    const { sent } = openLibrary(valueSteps(15));
    add("Wave");
    const plus = button("Add Range", panel());
    expect(plus.disabled).toBe(true);
    expect(text(panel())).toContain("16 steps; remove one");
    press(plus);
    expect(saved(sent).map((d) => must(d.steps).length)).toEqual([16]);
  });

  // @req US-907, FR-1629
  it("forgets a refused step", () => {
    const { sent, receive } = openLibrary();
    add("Wave");
    receive(refusal());
    add("Range");
    expect(kinds(saved(sent).at(-1))).toEqual(["Spread", "Range"]);
  });

  // @req US-907, FR-1629
  it("forgets a step that was on its way when the connection was lost", () => {
    const { sent, receive } = openLibrary();
    add("Wave");
    receive({ connected: false });
    receive({ connected: true });
    add("Range");
    expect(kinds(saved(sent).at(-1))).toEqual(["Spread", "Range"]);
  });
});

/** The project, then Chase open with Groups and fixtures closed by the operator. */
function groupsClosed() {
  const opened = open(two());
  click("Groups and fixtures", bar());
  press(definitionButton("Chase"));
  return opened;
}
/** What a second visit of Effects on this device shows. */
async function again() {
  await close();
  open(two());
}

describe("the two right panels", () => {
  // @req US-907, FR-1629
  it("shows Groups and fixtures again after the toggle closes the step library", async () => {
    open(two());
    press(definitionButton("Chase"));
    click("Step library", bar());
    click("Step library", bar());
    expect(stepPanel()).toBeNull();
    expect(groups()).not.toBeNull();
    await again();
    expect(groups()).not.toBeNull();
  });

  // @req US-907, FR-1629
  it.each(["the toggle", "leaving the definition"])(
    "leaves Groups and fixtures closed after %s closes the step library",
    async (way) => {
      groupsClosed();
      click("Step library", bar());
      if (way === "the toggle") click("Step library", bar());
      else click("All effects", tree());
      expect(stepPanel()).toBeNull();
      expect(groups()).toBeNull();
      await again();
      expect(groups()).toBeNull();
    },
  );

  // @req US-907, FR-1629
  it("stores nothing of the step library", async () => {
    groupsClosed();
    click("Step library", bar());
    await again();
    expect(heading()).toContain("Chase");
    expect(stepPanel()).toBeNull();
    expect(groups()).toBeNull();
    expect(toggle("Groups and fixtures").getAttribute("aria-pressed")).toBe("false");
  });

  // @req US-907, FR-1629
  it("shows the groups when Groups and fixtures is pressed over the step library", async () => {
    groupsClosed();
    click("Step library", bar());
    click("Groups and fixtures", bar());
    expect(stepPanel()).toBeNull();
    expect(groups()).not.toBeNull();
    await again();
    expect(groups()).not.toBeNull();
  });

  // @req US-907, FR-1629
  it("opens the groups after the drawer of the step library was closed", () => {
    open(two(), { panels: "drawer" });
    click("Effects", bar());
    press(definitionButton("Chase"));
    click("Step library", bar());
    click("Close", must(panel().closest<HTMLElement>('[role="dialog"]')));
    expect(stepPanel()).toBeNull();
    expect(toggle("Step library").getAttribute("aria-pressed")).toBe("false");
    click("Groups and fixtures", bar());
    expect(groups()).not.toBeNull();
    expect(stepPanel()).toBeNull();
  });

  // @req US-906, US-907, FR-1627, FR-1628
  it("stays on the step library with + New definition", () => {
    const { receive } = openLibrary();
    click("+ New definition", bar());
    receive({ show: with_(named("Effect 1")) });
    expect(heading()).toContain("Effect 1");
    expect(stepPanel()).not.toBeNull();
  });

  // @req US-907, FR-1629
  it("shows a folded group with matches as open while searching", () => {
    openLibrary();
    click("Fold Make", panel());
    type(must(panel().querySelector<HTMLInputElement>('input[aria-label="Search steps"]')), "wave");
    expect(button("Add Wave", panel())).toBeTruthy();
    const make = must(
      all("button[aria-expanded]", panel()).find((b) => /^(Fold|Unfold) Make$/.test(nameOf(b))),
    );
    expect(make.getAttribute("aria-expanded")).toBe("true");
  });
});

describe("a new definition whose answer is still open", () => {
  // @req US-906, FR-1628
  it("asks for Effect 1 again after it was refused", () => {
    const { sent, receive } = open(two());
    click("+ New definition", bar());
    receive(refusal());
    click("+ New definition", bar());
    expect(sent.filter((m) => m.type === "NewEffectDefinition")).toEqual([
      { type: "NewEffectDefinition", name: "Effect 1" },
      { type: "NewEffectDefinition", name: "Effect 1" },
    ]);
  });

  // @req US-906, FR-1628
  it("asks for Effect 1 again after a reconnect", () => {
    const { sent, receive } = open(two());
    click("+ New definition", bar());
    receive({ connected: false });
    receive({ connected: true });
    click("+ New definition", bar());
    expect(sent.filter((m) => m.type === "NewEffectDefinition")).toEqual([
      { type: "NewEffectDefinition", name: "Effect 1" },
      { type: "NewEffectDefinition", name: "Effect 1" },
    ]);
  });

  const ways = [
    {
      what: "+ New definition",
      name: "Effect 1",
      req: "FR-1628",
      ask: () => click("+ New definition", bar()),
    },
    {
      what: "+ Add",
      name: "Rainbow",
      req: "FR-1626",
      ask: () => click("Add Rainbow from the library", tree()),
    },
  ];
  const chosen = () =>
    all('button[aria-current="true"], [data-instance][aria-current="true"]', tree()).map(text);

  // @req US-905, US-906, FR-1626, FR-1628
  it.each(ways)(
    "opens and confirms after $what although another request was refused",
    ({ name, ask }) => {
      const { receive } = open(two(), { effectLibrary: LIBRARY });
      ask();
      receive(refusal());
      receive({ show: with_(named(name)) });
      expect(heading()).toContain(name);
      expect(confirmed(name)).toBe(true);
    },
  );

  // @req US-905, US-906, FR-1626, FR-1628
  it.each(ways)(
    "only confirms after $what when another definition was chosen meanwhile",
    ({ name, ask }) => {
      const { receive } = open(two(), { effectLibrary: LIBRARY });
      ask();
      press(definitionButton("Flat"));
      receive({ show: with_(named(name)) });
      expect(heading()).toContain("Flat");
      expect(confirmed(name)).toBe(true);
    },
  );

  // @req US-905, US-906, FR-1626, FR-1628
  it.each(ways)(
    "only confirms after $what when an effect was chosen meanwhile",
    ({ name, ask }) => {
      const { receive } = open(two(), { effectLibrary: LIBRARY });
      ask();
      press(must(all("button", tree()).find((b) => text(b) === "Back chase")));
      const before = chosen();
      receive({ show: with_(named(name)) });
      expect(document.querySelector("h1")).toBeNull();
      expect(chosen()).toEqual(before);
      expect(confirmed(name)).toBe(true);
    },
  );

  // @req US-906, FR-1628
  it("clears a search that would hide the new definition", () => {
    const { receive } = open(two());
    type(filter(), "front");
    click("+ New definition", bar());
    receive({ show: with_(named("Effect 1")) });
    expect(filter().value).toBe("");
    expect(definitionButton("Effect 1")).toBeTruthy();
  });

  // @req US-906, FR-1628
  it("keeps a search that shows the new definition", () => {
    const { receive } = open(two());
    type(filter(), "eff");
    click("+ New definition", bar());
    receive({ show: with_(named("Effect 1")) });
    expect(filter().value).toBe("eff");
    expect(definitionButton("Effect 1")).toBeTruthy();
  });

  // @req US-905, US-906, FR-1626, FR-1628
  it.each(ways)("scrolls the definition of $what into view", async ({ name, ask }) => {
    const scrolled: Element[] = [];
    Element.prototype.scrollIntoView = function (this: Element) {
      scrolled.push(this);
    };
    try {
      const { receive } = open(two(), { effectLibrary: LIBRARY });
      ask();
      receive({ show: with_(named(name)) });
      await tick();
      flushSync();
      const own = new RegExp(`More for ${name}$`);
      expect(
        scrolled.some(
          (e) =>
            tree().contains(e) &&
            (new RegExp(`^${name}\\s*0$`).test(text(e)) ||
              all("button", e).filter((b) => own.test(nameOf(b))).length === 1 ||
              e.getAttribute("data-effect") === name),
        ),
      ).toBe(true);
    } finally {
      delete (Element.prototype as Partial<Element>).scrollIntoView;
    }
  });
});
