// The short view bar of Effects and a new definition with one press
// (US-906, FR-1627, FR-1628).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import PhoneEffects from "../src/phone/PhoneEffects.svelte";
import type { ScreenContext } from "../src/screens/context";
import type { EffectDefinition } from "../src/protocol/EffectDefinition";
import { messages } from "../src/lib/messages.svelte";
import { chase, flat, state } from "./fixtures/effectscreen";
import { all, button, click, must, text } from "./fixtures/dom";
import {
  bar,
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
} from "./fixtures/effectsview";

beforeEach(reset);
afterEach(reset);

const running = () => two({ running_effects: ["Wash chase", "Still"] });
const controls = () => all("button, input", bar()).map(nameOf);
const LIST_BAR = [
  "Effects",
  "+ New definition",
  "Filter effects",
  "Stop all effects",
  "+ Effect",
  "Groups and fixtures",
];
const EDITOR_BAR = [
  "Effects",
  "+ New definition",
  "Filter effects",
  "Stop all effects",
  "+ Effect",
  "Step library",
  "Groups and fixtures",
];
const count = () =>
  must(all("*", bar()).find((e) => e.children.length === 0 && /\d+ of \d+|in this/.test(text(e))));
const follows = (a: Element, b: Element) =>
  Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);
const instanceButton = (name: string) =>
  must(all("button", tree()).find((b) => !b.getAttribute("aria-label") && text(b) === name));

describe("the view bar of Effects", () => {
  // @req US-906, FR-1627
  it("has the toggle, + New definition, search, count, actions and toggles in this order", () => {
    open(running());
    expect(controls()).toEqual(LIST_BAR);
    const search = must(bar().querySelector('input[aria-label="Filter effects"]'));
    expect(follows(search, count())).toBe(true);
    expect(follows(count(), button("Stop all effects", bar()))).toBe(true);
    expect(button("+ Effect", bar()).classList.contains("vb-primary")).toBe(true);
  });

  // @req US-906, FR-1627
  it("shows Step library only while a definition is open", () => {
    open(running());
    expect(controls()).toEqual(LIST_BAR);
    press(definitionButton("Chase"));
    expect(controls()).toEqual(EDITOR_BAR);
    press(instanceButton("Back chase"));
    expect(controls()).toEqual(LIST_BAR);
    press(definitionButton("Flat"));
    expect(controls()).toEqual(EDITOR_BAR);
    click("All effects", tree());
    expect(controls()).toEqual(LIST_BAR);
  });

  // @req US-906, FR-1627
  it("shows no chips of the running effects", () => {
    open(running());
    expect(document.querySelector('[aria-label="Running effects"]')).toBeNull();
    expect(all('[aria-label$="(running list)"]')).toEqual([]);
    expect(text(bar())).not.toContain("Running");
    expect(text(bar())).not.toContain("Wash chase");
  });

  // @req US-906, FR-1627
  it("marks running effects in the tree, which stops each, and Stop all stops both", () => {
    const { sent } = open(running());
    sent.length = 0;
    click("Stop Wash chase (tree)", tree());
    click("Stop Still (tree)", tree());
    click("Stop all effects", bar());
    expect(sent).toEqual([
      { type: "StopEffect", name: "Wash chase" },
      { type: "StopEffect", name: "Still" },
      { type: "StopAllEffects" },
    ]);
    expect(button("Start Back chase (tree)", tree())).toBeTruthy();
    expect(button("Stop all effects of Chase", tree())).toBeTruthy();
    expect(button("Stop all effects of Flat", tree())).toBeTruthy();
  });

  // @req US-906, FR-1627
  it("offers the definitions at + Effect", () => {
    open(running());
    click("+ Effect", bar());
    const menu = must(bar().querySelector('[role="menu"][aria-label="Definitions"]'));
    expect(all('[role="menuitem"]', menu)).toHaveLength(2);
  });

  // @req US-906, FR-1627
  it("keeps + Effect as the drop target of a group", () => {
    const { sent } = open(running());
    const group = must(all("button", must(groups())).find((b) => text(b).startsWith("Front")));
    group.dispatchEvent(new Event("dragstart", { bubbles: true }));
    flushSync();
    const primary = button("+ New effect on Front", bar());
    primary.dispatchEvent(new Event("drop", { bubbles: true, cancelable: true }));
    flushSync();
    press(must(bar().querySelector('[role="menuitem"]')));
    expect(sent).toContainEqual({
      type: "SetEffectInstance",
      instance: expect.objectContaining({ targets: [{ type: "Group", group: "Front" }] }),
    });
  });

  // @req US-906, FR-1627
  it("says in the message bar how to make a definition, and opens no window", () => {
    open(state([], { effects: { definitions: [], instances: [] } }));
    click("+ Effect", bar());
    expect(messages.current?.kind).toBe("hint");
    expect(messages.current?.text).toContain("+ New definition");
    expect(document.querySelector('[role="menu"]')).toBeNull();
    expect(document.querySelector('[role="dialog"]')).toBeNull();
  });

  // @req US-906, FR-1627
  it("leaves the phone layout of Effects unchanged", async () => {
    const view = mount(PhoneEffects, {
      target: document.body,
      props: {
        ctx: {
          show: two({ running_effects: ["Wash chase"] }),
          send: () => {},
          layout: "phone",
        } as unknown as ScreenContext,
      },
    });
    flushSync();
    const names = all("button").map(nameOf);
    expect(names[0]).toBe("Stop all");
    expect(names).toEqual(
      expect.arrayContaining(["Stop Wash chase", "Start Back chase", "Start Still"]),
    );
    expect(names).toHaveLength(7);
    expect(all("input, nav, [role=toolbar]")).toEqual([]);
    expect(text(document.body)).not.toMatch(/New definition|Step library|In this project/);
    await unmount(view);
  });
});

const named = (...names: string[]): EffectDefinition[] => names.map((name) => ({ ...flat, name }));
const project = (definitions: EffectDefinition[]) =>
  state([], { effects: { definitions, instances: [] } });
const created = (sent: { type: string }[]) => sent.filter((m) => m.type === "NewEffectDefinition");
const made = (name: string) => ({ type: "NewEffectDefinition", name });

describe("+ New definition", () => {
  // @req US-906, FR-1628
  it("creates Effect 2 between Effect 1 and Effect 3 and opens it without asking", () => {
    const { sent, receive } = open(project(named("Effect 1", "Effect 3")));
    click("+ New definition", bar());
    expect(created(sent)).toEqual([made("Effect 2")]);
    expect(document.querySelector('[role="dialog"]')).toBeNull();
    expect(document.querySelector("form")).toBeNull();
    receive({ show: project(named("Effect 1", "Effect 3", "Effect 2")) });
    expect(heading()).toContain("Effect 2");
    expect(definitionButton("Effect 2").getAttribute("aria-current")).toBe("true");
    expect(document.querySelector('[role="dialog"]')).toBeNull();
    expect(messages.current?.text).toContain("“Effect 2”");
  });

  // @req US-906, FR-1628
  it("starts at Effect 1 whatever the other names are", () => {
    const { sent, receive } = open(project([chase, ...named("Effect", "Effect 2")]));
    click("+ New definition", bar());
    expect(created(sent)).toEqual([made("Effect 1")]);
    receive({ show: project([chase, ...named("Effect", "Effect 2", "Effect 1")]) });
    expect(heading()).toContain("Effect 1");
  });

  // @req US-906, FR-1628
  it("creates and opens the first definition of a project", () => {
    const { sent, receive } = open(project([]));
    click("+ New definition", bar());
    expect(created(sent)).toEqual([made("Effect 1")]);
    receive({ show: project(named("Effect 1")) });
    expect(heading()).toContain("Effect 1");
  });

  // @req US-906, FR-1628
  it("gives two presses before the server answered two names", () => {
    const { sent, receive } = open(project(named("Effect 1", "Effect 3")));
    click("+ New definition", bar());
    click("+ New definition", bar());
    expect(created(sent)).toEqual([made("Effect 2"), made("Effect 4")]);
    receive({ show: project(named("Effect 1", "Effect 3", "Effect 2")) });
    receive({ show: project(named("Effect 1", "Effect 3", "Effect 2", "Effect 4")) });
    expect(heading()).toContain("Effect 4");
  });

  // @req US-906, FR-1628
  it("takes a number again once its definition is deleted", () => {
    const { sent, receive } = open(project([chase]));
    click("+ New definition", bar());
    receive({ show: project([chase, ...named("Effect 1")]) });
    receive({ show: project([chase]) });
    click("+ New definition", bar());
    expect(created(sent)).toEqual([made("Effect 1"), made("Effect 1")]);
  });

  // @req US-906, FR-1627, FR-1628
  it("keeps Rename in the ⋯ menu of the tree", () => {
    const { sent } = open(project(named("Effect 1")));
    click("More for Effect 1", tree());
    press(must(all('[role="menuitem"]', tree()).find((i) => text(i) === "Rename")));
    const field = must(document.querySelector<HTMLInputElement>("form input"));
    field.value = "Glow";
    field.dispatchEvent(new Event("input", { bubbles: true }));
    must(document.querySelector("form")).dispatchEvent(
      new Event("submit", { bubbles: true, cancelable: true }),
    );
    flushSync();
    expect(sent).toContainEqual({
      type: "RenameEffectDefinition",
      from: "Effect 1",
      to: "Glow",
    });
    expect(stepPanel()).toBeNull();
  });
});
