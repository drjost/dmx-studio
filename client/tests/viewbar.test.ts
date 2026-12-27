// The view bar as a component: zones, sub-views, search, menu, popover,
// panel toggles and what happens when it does not fit (US-643).
import { createRawSnippet, flushSync, mount, tick, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import ViewBar from "../src/components/ViewBar.svelte";
import { panelOpen, storePanel, storedTab, storeTab } from "../src/lib/viewbar";
import { liveProps } from "./fixtures/props.svelte";
import { all, button, click, key, text, must } from "./fixtures/dom";

let mounted: ReturnType<typeof mount> | undefined;

beforeEach(() => window.localStorage.clear());
afterEach(async () => {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = "";
  vi.restoreAllMocks();
});

const snippet = (html: string) => createRawSnippet(() => ({ render: () => html }));

function bar(patch: Record<string, unknown> = {}) {
  const done: string[] = [];
  const props = liveProps<Record<string, unknown>>({
    label: "Setup",
    left: { label: "Library", pressed: true, onToggle: () => done.push("left") },
    name: "Connections",
    tabs: {
      label: "Views",
      items: [
        { id: "a", label: "One" },
        { id: "b", label: "Two" },
      ],
      chosen: "a",
      onPick: (id: string) => done.push(`tab ${id}`),
    },
    filters: snippet('<span class="f">Filter</span>'),
    search: {
      label: "Search things",
      placeholder: "Name",
      value: "",
      oninput: (v: string) => done.push(`search ${v}`),
    },
    status: snippet("<span>3 things</span>"),
    actions: [{ label: "Locate", run: () => done.push("locate") }],
    primary: { label: "+ Add", run: () => done.push("add") },
    help: snippet("<p>A legend</p>"),
    menu: [
      { label: "Duplicate", shortcut: "Ctrl+D", disabled: true, run: () => done.push("dup") },
      { label: "Connections", run: () => done.push("connections") },
    ],
    right: [{ label: "Properties", pressed: false, onToggle: () => done.push("right") }],
    ...patch,
  });
  mounted = mount(ViewBar as never, { target: document.body, props });
  flushSync();
  return { done, props };
}

const zones = () =>
  all("[data-zone]", document.querySelector(".viewbar") as Element).map((z) =>
    z.getAttribute("data-zone"),
  );

describe("the zones of the view bar", () => {
  // @req US-643, FR-1080, FR-1081
  it("stand in the fixed order", () => {
    bar();
    expect(all(".viewbar")).toHaveLength(1);
    expect(zones()).toEqual([
      "left",
      "name",
      "tabs",
      "filters",
      "search",
      "status",
      "actions",
      "primary",
      "help",
      "menu",
      "right",
    ]);
  });

  // @req US-643, FR-1081
  it("leave out what a view lacks without moving the others", () => {
    bar({ left: undefined, name: undefined, filters: undefined, primary: undefined });
    expect(zones()).toEqual(["tabs", "search", "status", "actions", "help", "menu", "right"]);
  });
});

describe("sub-views and search", () => {
  // @req US-643, FR-1082
  it("marks the chosen sub-view and reports a pick", () => {
    const { done } = bar();
    const tabs = all('[role="tablist"] [role="tab"]');
    expect(tabs.map((t) => t.getAttribute("aria-selected"))).toEqual(["true", "false"]);
    click("Two");
    expect(done).toEqual(["tab b"]);
  });

  // @req US-643, FR-1082
  it("keeps the chosen sub-view on the device", () => {
    expect(storedTab("Setup")).toBeNull();
    storeTab("Setup", "Addresses");
    expect(storedTab("Setup")).toBe("Addresses");
    expect(storedTab("Channels")).toBeNull();
  });

  // @req US-643, FR-1083
  it("has one search field with a clear button and Escape", () => {
    const { done, props } = bar();
    const input = must(document.querySelector<HTMLInputElement>('[aria-label="Search things"]'));
    expect(input.placeholder).toBe("Name");
    expect(document.querySelector('[aria-label="Clear search"]')).toBeNull();
    input.value = "par";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    props["search"] = { ...(props["search"] as object), value: "par" };
    flushSync();
    click("Clear search");
    key(input, "Escape");
    expect(done).toEqual(["search par", "search ", "search "]);
  });
});

describe("actions, menu and popover", () => {
  // @req US-643, FR-1084
  it("fills only the primary button", () => {
    bar();
    expect(all(".vb-primary").map(text)).toEqual(["+ Add"]);
    expect(button("Locate").classList.contains("vb-primary")).toBe(false);
  });

  // @req US-643, FR-1085
  it("lists rare actions with shortcut and disabled state and closes on a choice", () => {
    const { done } = bar();
    expect(document.querySelector('[role="menu"]')).toBeNull();
    click("More actions");
    const items = all('[role="menuitem"]');
    expect(items.map(text)).toEqual(["Duplicate Ctrl+D", "Connections"]);
    expect((items[0] as HTMLButtonElement).disabled).toBe(true);
    (items[1] as HTMLElement).click();
    flushSync();
    expect(done).toEqual(["connections"]);
    expect(document.querySelector('[role="menu"]')).toBeNull();
  });

  // @req US-643, FR-1085, FR-1086
  it("closes menu and popover on Escape and on a press outside", () => {
    bar();
    for (const open of ["More actions", "Help"]) {
      const popup = () => document.querySelector(".vb-pop");
      click(open);
      expect(popup()).not.toBeNull();
      key(document.body, "Escape");
      expect(popup()).toBeNull();
      click(open);
      document.body.dispatchEvent(new Event("pointerdown", { bubbles: true }));
      flushSync();
      expect(popup()).toBeNull();
    }
  });

  // @req US-643, FR-1086
  it("shows the legend only in the ? popover, closed by a second press", () => {
    bar();
    expect(document.body.textContent).not.toContain("A legend");
    click("Help");
    expect(document.body.textContent).toContain("A legend");
    click("Help");
    expect(document.body.textContent).not.toContain("A legend");
  });
});

describe("panel toggles", () => {
  // @req US-643, FR-1087
  it("show whether the panel is open and report a press", () => {
    const { done } = bar();
    expect(button("Library").getAttribute("aria-pressed")).toBe("true");
    expect(button("Properties").getAttribute("aria-pressed")).toBe("false");
    click("Library");
    click("Properties");
    expect(done).toEqual(["left", "right"]);
  });

  // @req US-643, FR-1087
  it("are remembered per view and side", () => {
    expect(panelOpen("Setup", "left", true)).toBe(true);
    storePanel("Setup", "left", false);
    expect(panelOpen("Setup", "left", true)).toBe(false);
    expect(panelOpen("Setup", "right", true)).toBe(true);
    expect(panelOpen("Channels", "left", true)).toBe(true);
  });
});

describe("a bar that does not fit", () => {
  /** 500 px of room; actions and filters take 200 px each. */
  function narrow(base: number) {
    vi.spyOn(Element.prototype, "clientWidth", "get").mockReturnValue(500);
    vi.spyOn(Element.prototype, "scrollWidth", "get").mockImplementation(function (this: Element) {
      return (
        base +
        (this.querySelector('[data-zone="actions"]') ? 200 : 0) +
        (this.querySelector('[data-zone="filters"]') ? 200 : 0)
      );
    });
  }
  const kept = () => {
    expect(button("Library")).toBeTruthy();
    expect(button("Properties")).toBeTruthy();
    expect(document.querySelector('[role="tablist"]')).not.toBeNull();
    expect(document.querySelector('[aria-label="Search things"]')).not.toBeNull();
    expect(button("+ Add")).toBeTruthy();
  };

  // @req US-643, FR-1088
  it("moves the actions other than the primary into the menu first", async () => {
    narrow(300);
    const { done } = bar();
    await tick();
    expect(zones()).toContain("filters");
    expect(zones()).not.toContain("actions");
    kept();
    click("More actions");
    expect(all('[role="menuitem"]').map(text)).toEqual([
      "Locate",
      "Duplicate Ctrl+D",
      "Connections",
    ]);
    click("Locate");
    expect(done).toEqual(["locate"]);
  });

  // @req US-643, FR-1088
  it("moves the filters next", async () => {
    narrow(450);
    bar();
    await tick();
    expect(zones()).not.toContain("filters");
    kept();
    click("More actions");
    expect(document.querySelector('[role="menu"] .f')).not.toBeNull();
  });
});

describe("the view bar on the phone", () => {
  // @req US-643, FR-1089
  it("lists the primary first, then filters, actions, panels and the legend", () => {
    const { done } = bar({ phone: true, name: undefined, status: undefined });
    expect(zones()).toEqual(["tabs", "find", "menu"]);
    click("More actions");
    const pop = must(document.querySelector('[role="menu"]'));
    const order = [...pop.children].map(text);
    expect(order).toEqual([
      "+ Add",
      "Filter",
      "Locate",
      "Duplicate Ctrl+D",
      "Connections",
      "Library",
      "Properties",
      "A legend",
    ]);
    click("Properties");
    expect(done).toEqual(["right"]);
  });
});
