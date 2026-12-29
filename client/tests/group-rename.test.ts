// Renaming a group in place in the Setup patch tree (US-701).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, describe, expect, it } from "vitest";
import PatchTree from "../src/screens/setup/PatchTree.svelte";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import { all, click, key, must, text } from "./fixtures/dom";
import { show } from "./fixtures/show";

let mounted: ReturnType<typeof mount> | undefined;

afterEach(async () => {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = "";
});

function tree() {
  const sent: ClientMessage[] = [];
  const selections: number[][] = [];
  mounted = mount(PatchTree, {
    target: document.body,
    props: {
      show: show(),
      selection: [],
      select: (ids: number[]) => selections.push(ids),
      send: (m: ClientMessage) => sent.push(m),
      onmode: () => {},
    },
  });
  flushSync();
  return { sent, selections };
}

const header = () => must(document.querySelector('section[aria-label="Pars"] .header'));
const name = () => must(header().querySelector(".name")) as HTMLButtonElement;
const field = () => header().querySelector('input[aria-label="Group name"]') as HTMLInputElement;
const open = () =>
  must(header().querySelector('[aria-label="Open or close Pars"]')).getAttribute("aria-expanded");

/** A double click as a browser sends it: two clicks and then dblclick. */
function doubleClick(element: Element) {
  for (const detail of [1, 2]) {
    element.dispatchEvent(new MouseEvent("click", { bubbles: true, detail }));
    flushSync();
  }
  element.dispatchEvent(new MouseEvent("dblclick", { bubbles: true, detail: 2 }));
  flushSync();
}
function type(value: string) {
  field().value = value;
  field().dispatchEvent(new Event("input", { bubbles: true }));
  flushSync();
}
function blur() {
  field().dispatchEvent(new Event("blur"));
  flushSync();
}
const reason = () => text(header().querySelector('[role="alert"]'));

describe("renaming a group in place", () => {
  // @req US-701, FR-1264
  it("turns the name into a field with all of it selected, without folding", () => {
    const { selections } = tree();
    doubleClick(name());
    expect(field().value).toBe("Pars");
    expect(document.activeElement).toBe(field());
    expect([field().selectionStart, field().selectionEnd]).toEqual([0, 4]);
    expect(open()).toBe("true");
    // Only the first of the two clicks selects the group.
    expect(selections).toHaveLength(1);
  });

  // @req US-701, FR-1264
  it.each(["F2", "Enter"])("starts with %s on the header that has the focus", (pressed) => {
    tree();
    key(name(), pressed);
    expect(field().value).toBe("Pars");
  });

  // @req US-701, FR-1264
  it("starts with F2 on another button of the header, and keeps Rename in the menu", () => {
    tree();
    key(must(header().querySelector(".fold")), "F2");
    expect(field().value).toBe("Pars");
    key(field(), "Escape");
    click("Menu of Pars");
    click("Rename Pars");
    expect(all("button", header()).map(text)).toContain("Rename");
    expect(all("button", header()).map(text)).toContain("Cancel");
  });

  // @req US-701, FR-1265
  it.each([
    ["Enter", () => key(field(), "Enter")],
    ["moving the focus away", blur],
  ])("renames on %s", (_, finish) => {
    const { sent } = tree();
    doubleClick(name());
    type("Front wash");
    finish();
    expect(sent).toEqual([{ type: "RenameGroup", from: "Pars", to: "Front wash" }]);
    expect(field()).toBeNull();
  });

  // @req US-701, FR-1265
  it("keeps the name on Escape", () => {
    const { sent } = tree();
    doubleClick(name());
    type("Front wash");
    key(field(), "Escape");
    expect(field()).toBeNull();
    expect(text(name())).toBe("Pars");
    expect(sent).toEqual([]);
  });

  // @req US-701, FR-1266
  it.each([
    ["", "A group needs a name."],
    ["Spots", "A group named “Spots” already exists."],
  ])("keeps the field open for %j and says why", (entered, why) => {
    const { sent } = tree();
    doubleClick(name());
    type(entered);
    key(field(), "Enter");
    expect(field().value).toBe(entered);
    expect(reason()).toBe(why);
    blur();
    expect(field()).not.toBeNull();
    expect(sent).toEqual([]);
    type("Front");
    key(field(), "Enter");
    expect(sent).toEqual([{ type: "RenameGroup", from: "Pars", to: "Front" }]);
  });
});
