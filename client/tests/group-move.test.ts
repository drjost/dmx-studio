import { flushSync, mount, unmount } from "svelte";
import { afterEach, expect, it } from "vitest";
import PatchTree from "../src/screens/setup/PatchTree.svelte";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import { click, must } from "./fixtures/dom";
import { show } from "./fixtures/show";

let mounted: ReturnType<typeof mount>;

afterEach(async () => {
  await unmount(mounted);
});

function tree() {
  const sent: ClientMessage[] = [];
  let selection = [1, 2, 3];
  mounted = mount(PatchTree, {
    target: document.body,
    props: {
      show: show(),
      selection,
      select: (ids: number[]) => {
        selection = ids;
      },
      send: (message: ClientMessage) => sent.push(message),
      onmode: () => {},
    },
  });
  flushSync();
  return { sent, selected: () => selection };
}

const header = (name: string) =>
  must(document.querySelector(`section[aria-label="${name}"] .header`));

const newGroup = () => must(document.querySelector(`[aria-label="New group"]`));

function drag(name: string, to: string, target: () => Element = () => header(to)) {
  const row = must(document.querySelector(`[aria-label="Select ${name}"]`)?.closest("[draggable]"));
  const data = new Map<string, string>();
  const dataTransfer = {
    setData: (key: string, value: string) => data.set(key, value),
    getData: (key: string) => data.get(key) ?? "",
    get types() {
      return [...data.keys()];
    },
  };
  const event = (type: string) =>
    Object.assign(new Event(type, { bubbles: true, cancelable: true }), { dataTransfer });
  row.dispatchEvent(event("dragstart"));
  expect(target().dispatchEvent(event("dragover"))).toBe(false);
  target().dispatchEvent(event("drop"));
  flushSync();
}

const removed = [
  { type: "SetGroupFixtures", name: "Pars", fixtures: [] },
  { type: "SetGroupFixtures", name: "Spots", fixtures: [4] },
];

// @req US-136, FR-317
it("drops all three selected fixtures on No group and keeps them selected", () => {
  const { sent, selected } = tree();
  drag("Par 1", "No group");
  expect(sent).toEqual(removed);
  expect(selected()).toEqual([1, 2, 3]);
});

// @req US-136, FR-317
it("moves only the unselected row being dragged and selects it", () => {
  const { sent, selected } = tree();
  drag("Spot 2", "Pars");
  expect(sent).toEqual([{ type: "SetGroupFixtures", name: "Pars", fixtures: [2, 1, 4] }]);
  expect(selected()).toEqual([4]);
});

// @req US-136, FR-318
it("counts and moves only selected fixtures outside the target group", () => {
  const { sent } = tree();
  click("Move 1 more here", header("Pars"));
  expect(sent).toEqual([{ type: "SetGroupFixtures", name: "Pars", fixtures: [2, 1, 3] }]);
});

// @req US-136, FR-318
it("counts and removes three selected fixtures even when that empties a group", () => {
  const { sent } = tree();
  click("Remove 3 from group", header("No group"));
  expect(sent).toEqual(removed);
});

// @req FR-1610
it("drops all three selected fixtures on New group and keeps exactly them selected", () => {
  const { sent, selected } = tree();
  drag("Par 1", "New group", newGroup);
  expect(sent).toEqual([{ type: "SaveGroup", name: "Group 1", fixtures: [1, 2, 3] }]);
  expect(selected()).toEqual([1, 2, 3]);
});

// @req FR-1610
it("selects exactly the unselected row dropped on New group", () => {
  const { sent, selected } = tree();
  drag("Spot 2", "New group", newGroup);
  expect(sent).toEqual([{ type: "SaveGroup", name: "Group 1", fixtures: [4] }]);
  expect(selected()).toEqual([4]);
});
