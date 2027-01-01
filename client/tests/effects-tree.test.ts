// The effects tree and the one view bar of Effects (US-708, ADR-0137).
import { flushSync, mount, tick, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import EffectsScreen from "../src/screens/EffectsScreen.svelte";
import type { ScreenContext } from "../src/screens/context";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { State } from "../src/protocol/State";
import { forgetSearches } from "../src/lib/viewbar";
import { liveProps } from "./fixtures/props.svelte";
import { make, state } from "./fixtures/effectscreen";
import { all, button, click, text, must } from "./fixtures/dom";

let mounted: ReturnType<typeof mount> | undefined;

beforeEach(() => {
  window.localStorage.clear();
  forgetSearches();
});
afterEach(async () => {
  await leave();
  vi.restoreAllMocks();
});
async function leave() {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = "";
}

const two = (patch: Partial<State> = {}) =>
  state(
    [
      make(),
      make({ name: "Back chase", targets: [{ type: "Group", group: "Front" }], order: [] }),
      make({ name: "Still", definition: "Flat", targets: [], order: [] }),
    ],
    patch,
  );

function open(show: State = two(), patch: Partial<ScreenContext> = {}) {
  const sent: ClientMessage[] = [];
  const props = liveProps<{ ctx: ScreenContext }>({
    ctx: {
      show,
      send: (m: ClientMessage) => sent.push(m),
      layout: "wide",
      width: 1440,
      height: 900,
      panels: "side",
      selection: [],
      select: () => {},
      open: () => {},
      connected: true,
      section: undefined,
      ...patch,
    } as unknown as ScreenContext,
  });
  mounted = mount(EffectsScreen, { target: document.body, props });
  flushSync();
  const update = (next: State) => {
    props.ctx = { ...props.ctx, show: next };
    flushSync();
  };
  return { sent, update };
}

const bar = () => must(document.querySelector<HTMLElement>(".viewbar"));
const zones = () => all("[data-zone]", bar()).map((z) => z.getAttribute("data-zone"));
const tree = () => must(document.querySelector('nav[aria-label="Definitions and effects"]'));
const groups = () => document.querySelector('nav[aria-label="Groups and fixtures"]');
const nodes = () => all("[data-effect] > .node .pick", tree()).map(text);
const instances = () => all("[data-instance] .pick", tree()).map(text);
const rows = () => all("article").map((a) => a.getAttribute("aria-label"));
const chosenRow = () =>
  document.querySelector('[aria-current="true"] > article')?.getAttribute("aria-label");
const editor = () => document.querySelector(".editor");
const pick = (name: string) => {
  const found = all(".pick", tree()).find((b) => text(b) === name);
  (must(found) as HTMLElement).click();
  flushSync();
};
const search = (value: string) => {
  const field = must(bar().querySelector<HTMLInputElement>('input[aria-label="Filter effects"]'));
  field.value = value;
  field.dispatchEvent(new Event("input", { bubbles: true }));
  flushSync();
};
const menuOf = (name: string) => {
  click(`More for ${name}`, tree());
  return all('[role="menuitem"]', tree()) as HTMLButtonElement[];
};

describe("the effects tree", () => {
  // @req US-708, FR-1291
  it("lists the effects with their number of instances, which fold", () => {
    open();
    expect(nodes()).toEqual(["Chase 2", "Flat 1"]);
    expect(instances()).toEqual(["Wash chase", "Back chase", "Still"]);
    click("Fold Chase", tree());
    expect(instances()).toEqual(["Still"]);
    click("Unfold Chase", tree());
    expect(instances()).toHaveLength(3);
  });

  // @req US-708, FR-1291
  it("is opened and closed by the toggle Effects of the view bar", async () => {
    open();
    click("Effects", bar());
    expect(document.querySelector('nav[aria-label="Definitions and effects"]')).toBeNull();
    await leave();
    open();
    expect(document.querySelector('nav[aria-label="Definitions and effects"]')).toBeNull();
    click("Effects", bar());
    expect(tree()).toBeTruthy();
  });

  // @req US-708, FR-1291
  it("is a drawer below the width of the side panels, closed by a choice", () => {
    open(two(), { panels: "drawer" });
    expect(document.querySelector('nav[aria-label="Definitions and effects"]')).toBeNull();
    click("Effects", bar());
    pick("Chase 2");
    expect(document.querySelector('nav[aria-label="Definitions and effects"]')).toBeNull();
    expect(editor()).not.toBeNull();
  });

  // @req US-708, FR-1292
  it("starts and stops an instance with the button before its name", () => {
    const { sent } = open(two({ running_effects: ["Wash chase"] }));
    sent.length = 0;
    click("Stop Wash chase (tree)", tree());
    click("Start Back chase (tree)", tree());
    expect(sent).toEqual([
      { type: "StopEffect", name: "Wash chase" },
      { type: "StartEffect", name: "Back chase" },
    ]);
  });

  // @req US-708, FR-1293
  it("stops every running instance of an effect, else starts all", () => {
    const { sent, update } = open(two({ running_effects: ["Back chase"] }));
    sent.length = 0;
    click("Stop all effects of Chase", tree());
    expect(sent).toEqual([{ type: "StopEffect", name: "Back chase" }]);
    sent.length = 0;
    update(two());
    click("Start all effects of Chase", tree());
    expect(sent).toEqual([
      { type: "StartEffect", name: "Wash chase" },
      { type: "StartEffect", name: "Back chase" },
    ]);
  });

  // @req US-708, FR-1294
  it("makes a new instance with + and shows it selected", () => {
    const show = two();
    const { sent, update } = open(show);
    pick("Flat 1");
    click("New effect of Chase", tree());
    expect(sent).toContainEqual({
      type: "SetEffectInstance",
      instance: { name: "Chase", definition: "Chase", targets: [] },
    });
    const made = make({ name: "Chase", targets: [], order: [] });
    update(state([...(show.effects?.instances ?? []), made]));
    expect(instances()).toContain("Chase");
    expect(rows()).toEqual(["Chase", "Back chase", "Wash chase"]);
    expect(chosenRow()).toBe("Chase");
    expect(button("Choose targets of Chase").getAttribute("aria-expanded")).toBe("true");
  });

  // FR-1295 keeps its marker here until FR-1625 replaces it.
  // @req US-905, US-906, FR-1295, FR-1625, FR-1627, FR-1628
  it("has the library in the tree and + New definition in the view bar", () => {
    const { sent } = open(two(), { effectLibrary: [] });
    expect(sent).toContainEqual({ type: "ListEffectLibrary" });
    expect(text(tree())).toContain("Store in library");
    const foot = all("button", tree()).map(text);
    expect(foot).not.toContain("From library");
    expect(foot).not.toContain("+ New definition");
    click("+ New definition", bar());
    expect(sent).toContainEqual({ type: "NewEffectDefinition", name: "Effect 1" });
  });

  // @req US-708, FR-1296
  it("offers Rename, Copy, Store in library and Delete for an effect", () => {
    const { sent } = open();
    let items = menuOf("Flat");
    expect(items.map(text)).toEqual(["Rename", "Copy", "Store in library", "Delete"]);
    must(items[2]).click();
    flushSync();
    expect(sent).toContainEqual({ type: "SaveEffectToLibrary", name: "Flat" });
    items = menuOf("Flat");
    must(items[3]).click();
    flushSync();
    expect(document.body.textContent).toContain("Delete “Flat” and its effects Still?");
    must(document.querySelector("form")).dispatchEvent(
      new Event("submit", { bubbles: true, cancelable: true }),
    );
    flushSync();
    expect(sent).toContainEqual({ type: "DeleteEffectDefinition", name: "Flat", confirmed: true });
  });

  // @req US-708, FR-1297
  it("shows the definition of an effect node in the editor", () => {
    open();
    pick("Flat 1");
    expect(rows()).toEqual([]);
    expect(text(must(editor()).querySelector(".heading"))).toContain("Flat");
    expect(document.body.textContent).toContain("Where used");
    // "Where used" selects the instance in the tree.
    click(
      text(must(all(".used .instance")[0])),
      must(document.querySelector('[aria-label="Where used"]')),
    );
    expect(editor()).toBeNull();
    expect(chosenRow()).toBe("Still");
    expect(tree().querySelector('[data-instance][aria-current="true"]')?.textContent).toContain(
      "Still",
    );
  });

  // @req US-708, FR-1298
  it("shows the rows of the effect of a chosen instance, which it marks", async () => {
    const scrolled: (string | null)[] = [];
    Element.prototype.scrollIntoView = function (this: Element) {
      scrolled.push(this.querySelector("article")?.getAttribute("aria-label") ?? null);
    };
    try {
      open();
      pick("Back chase");
      expect(rows()).toEqual(["Back chase", "Wash chase"]);
      expect(chosenRow()).toBe("Back chase");
      await tick();
      expect(scrolled).toContain("Back chase");
    } finally {
      delete (Element.prototype as Partial<Element>).scrollIntoView;
    }
  });

  // @req US-708, FR-1298
  it("keeps the mark on a renamed instance", () => {
    const { update } = open();
    pick("Back chase");
    update(
      state([
        make(),
        make({ name: "Rear", targets: [{ type: "Group", group: "Front" }], order: [] }),
        make({ name: "Still", definition: "Flat", targets: [], order: [] }),
      ]),
    );
    expect(chosenRow()).toBe("Rear");
  });

  // @req US-708, FR-1299
  it("shows every instance with All effects, and opens as it was left", async () => {
    open();
    expect(rows()).toEqual(["Still", "Back chase", "Wash chase"]);
    pick("Flat 1");
    await leave();
    open();
    expect(editor()).not.toBeNull();
    pick("All effects");
    expect(rows()).toHaveLength(3);
    pick("Wash chase");
    await leave();
    open();
    expect(rows()).toEqual(["Back chase", "Wash chase"]);
    expect(chosenRow()).toBe("Wash chase");
  });

  // FR-1300 keeps its marker here until FR-1627 replaces it.
  // @req US-708, FR-1300, FR-1627
  it("has one view bar without sub-views whatever the main area shows", () => {
    open(two({ running_effects: ["Wash chase"] }));
    const expected = ["left", "search", "status", "actions", "primary", "right"];
    for (const choose of ["All effects", "Chase 2", "Still"]) {
      pick(choose);
      expect(all(".viewbar")).toHaveLength(1);
      expect(zones().filter((z) => expected.includes(z ?? ""))).toEqual(expected);
      expect(bar().querySelector('[role="tablist"]')).toBeNull();
      expect(text(bar())).toContain("in this project");
      expect(button("+ Effect", bar())).toBeTruthy();
    }
  });

  // @req US-708, FR-1301
  it("has Groups and fixtures as the right panel", async () => {
    open();
    expect(must(groups()).compareDocumentPosition(tree()) & Node.DOCUMENT_POSITION_PRECEDING).toBe(
      Node.DOCUMENT_POSITION_PRECEDING,
    );
    click("Groups and fixtures", bar());
    expect(groups()).toBeNull();
    expect(tree()).toBeTruthy();
    await leave();
    open();
    expect(groups()).toBeNull();
  });

  // @req US-708, FR-1302
  it("limits the tree and the rows to the names and targets of the search", () => {
    open();
    click("Fold Chase", tree());
    search("front");
    expect(nodes()).toEqual(["Chase 2"]);
    expect(instances()).toEqual(["Back chase"]);
    expect(rows()).toEqual(["Back chase"]);
    search("flat");
    expect(nodes()).toEqual(["Flat 1"]);
    expect(instances()).toEqual([]);
    expect(rows()).toEqual([]);
    search("");
    expect(nodes()).toEqual(["Chase 2", "Flat 1"]);
  });
});

describe("Apply to of an instance", () => {
  // Wash 1 is in Wash and in Front: it stands under both, and the list
  // once failed with each_key_duplicate.
  // @req FR-960
  it("lists a fixture under each of its groups", () => {
    open();
    click("Choose targets of Wash chase");
    const items = all(".pop.targets .item .grow").map(text);
    expect(items.filter((label) => label === "Wash 1")).toHaveLength(2);
    expect(items).toContain("Front");
  });
});
