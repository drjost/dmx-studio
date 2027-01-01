// The definitions of the project and of the library in one tree
// (US-905, FR-1625, FR-1626).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App from "../src/App.svelte";
import { messages } from "../src/lib/messages.svelte";
import { chase, flat, state } from "./fixtures/effectscreen";
import { all, button, click, key, must, text } from "./fixtures/dom";
import {
  bar,
  definitionButton,
  heading,
  nameOf,
  open,
  press,
  reset,
  tree,
  two,
  type,
} from "./fixtures/effectsview";

let app: ReturnType<typeof mount> | undefined;

beforeEach(reset);
afterEach(async () => {
  if (app) await unmount(app);
  app = undefined;
  await reset();
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const LIBRARY = ["Chase", "Rainbow"];
const rainbow = { ...flat, name: "Rainbow" };
const withDefinitions = (...more: (typeof flat)[]) =>
  two({
    effects: { definitions: [chase, flat, ...more], instances: must(two().effects).instances },
  });

/** A branch of the tree by its accessible name. */
const branch = (name: string) =>
  must(tree().querySelector<HTMLElement>(`[aria-label="${name}"]:not(button)`));
const names = (name: string) => all("button", branch(name)).map(nameOf);
const offered = () =>
  names("Library")
    .map((n) => /^Add (.*) from the library$/.exec(n)?.[1])
    .filter((n) => n !== undefined);
const search = (value: string) =>
  type(must(bar().querySelector<HTMLInputElement>('input[aria-label="Filter effects"]')), value);
const current = () => all('button[aria-current="true"]', tree()).map(text);
const libraryDelete = (name: string) => {
  press(button(`More for ${name} in the library`, tree()));
  press(must(all('[role="menuitem"]', tree()).find((item) => text(item) === "Delete")) as Element);
};
const before = (a: Element, b: Element) =>
  Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING);

describe("the two branches of the effects tree", () => {
  // @req US-905, FR-1625
  it("asks for the library when Effects is shown", () => {
    const { sent } = open(two());
    expect(sent).toContainEqual({ type: "ListEffectLibrary" });
  });

  // @req US-905, FR-1625
  it("asks for the library once per connection, not at every change of the project", () => {
    const { sent, receive } = open(two());
    const asked = () => sent.filter((m) => m.type === "ListEffectLibrary").length;
    expect(asked()).toBe(1);
    receive({ show: withDefinitions(rainbow) });
    receive({ show: two() });
    expect(asked()).toBe(1);
    receive({ connected: false });
    receive({ connected: true });
    expect(asked()).toBe(2);
  });

  // @req US-905, FR-1625
  it("shows In this project and then Library below All effects", () => {
    open(two(), { effectLibrary: LIBRARY });
    const project = branch("In this project");
    const library = branch("Library");
    expect(before(button("All effects", tree()), project)).toBe(true);
    expect(before(project, library)).toBe(true);
    const shown = text(tree());
    expect(shown.indexOf("All effects")).toBeLessThan(shown.indexOf("In this project"));
    expect(shown.indexOf("In this project")).toBeLessThan(shown.indexOf("Library"));
  });

  // @req US-905, FR-1625
  it("shows Chase of both in the project with its effects and in the library with + Add", () => {
    open(two(), { effectLibrary: LIBRARY });
    const project = branch("In this project");
    expect(text(project)).toContain("Wash chase");
    expect(text(project)).toContain("Back chase");
    const add = button("Add Chase from the library", branch("Library"));
    expect(text(add)).toBe("+ Add");
    expect(text(branch("Library"))).toContain("Chase");
    expect(text(branch("Library"))).not.toContain("Wash chase");
    expect(offered()).toEqual(LIBRARY);
    expect(names("In this project").filter((n) => n.startsWith("Add "))).toEqual([]);
  });

  // @req US-905, FR-1625
  it("keeps all functions of the tree in the branch In this project", () => {
    const { sent } = open(two({ running_effects: ["Wash chase"] }), { effectLibrary: LIBRARY });
    const project = branch("In this project");
    expect(names("In this project")).toEqual(
      expect.arrayContaining([
        "Fold Chase",
        "Stop all effects of Chase",
        "More for Chase",
        "New effect of Chase",
        "Stop Wash chase (tree)",
        "Start Back chase (tree)",
        "Start Still (tree)",
      ]),
    );
    press(button("More for Flat", project));
    expect(all('[role="menuitem"]', project).map(text)).toEqual([
      "Rename",
      "Copy",
      "Store in library",
      "Delete",
    ]);
    press(must(all('[role="menuitem"]', project)[2]));
    expect(sent).toContainEqual({ type: "SaveEffectToLibrary", name: "Flat" });
  });

  // @req US-905, FR-1625
  it("has no buttons at the foot of the tree and no window Effect library", () => {
    open(two(), { effectLibrary: LIBRARY });
    const shown = all("button", tree()).map(text);
    expect(shown).not.toContain("From library");
    expect(shown).not.toContain("+ New definition");
    expect(document.querySelector('[role="dialog"][aria-label="Effect library"]')).toBeNull();
  });

  // @req US-905, FR-1625
  it("says that the library is for every project", () => {
    open(two(), { effectLibrary: LIBRARY });
    expect(text(branch("Library"))).toContain("every project");
  });

  // @req US-905, FR-1625
  it("says in an empty library how a definition gets there", () => {
    open(two(), { effectLibrary: [] });
    expect(text(branch("Library"))).toContain("every project");
    expect(text(branch("Library"))).toContain("Store in library");
    expect(offered()).toEqual([]);
  });

  // @req US-905, FR-1625
  it("limits both branches to what matches the search", () => {
    open(two(), { effectLibrary: LIBRARY });
    search("rain");
    expect(offered()).toEqual(["Rainbow"]);
    expect(names("In this project")).not.toContain("More for Chase");
    expect(names("In this project")).not.toContain("More for Flat");
    search("chase");
    expect(offered()).toEqual(["Chase"]);
    expect(names("In this project")).toContain("More for Chase");
    expect(names("In this project")).not.toContain("More for Flat");
    search("");
    expect(offered()).toEqual(LIBRARY);
    expect(names("In this project")).toContain("More for Flat");
  });

  // @req US-905, FR-1625
  it("is used with the keyboard: every branch entry and + button takes the focus", () => {
    open(two(), { effectLibrary: LIBRARY });
    const wanted = [
      button("Fold Chase", branch("In this project")),
      definitionButton("Chase"),
      button("Start Wash chase (tree)", branch("In this project")),
      button("More for Chase", branch("In this project")),
      button("New effect of Chase", branch("In this project")),
      button("Add Rainbow from the library", branch("Library")),
      button("More for Rainbow in the library", branch("Library")),
    ];
    for (const control of wanted) {
      expect(control.tagName, nameOf(control)).toBe("BUTTON");
      expect(control.tabIndex, nameOf(control)).toBeGreaterThanOrEqual(0);
      control.focus();
      expect(document.activeElement, nameOf(control)).toBe(control);
    }
    const more = button("More for Rainbow in the library", tree());
    press(more);
    expect(more.getAttribute("aria-expanded")).toBe("true");
    key(more, "Escape");
    expect(more.getAttribute("aria-expanded")).toBe("false");
    expect(all('[role="menuitem"]', tree())).toEqual([]);
  });
});

describe("Delete of a definition of the library", () => {
  // @req US-905, FR-1625
  it("asks in the ⋯ menu and keeps the definition with Keep", () => {
    const { sent } = open(two(), { effectLibrary: LIBRARY });
    sent.length = 0;
    press(button("More for Chase in the library", tree()));
    expect(all('[role="menuitem"]', tree()).map(text)).toEqual(["Delete"]);
    press(must(all('[role="menuitem"]', tree())[0]));
    expect(text(document.body)).toContain(
      "Delete “Chase” from the library? Projects keep their copies.",
    );
    expect(sent).toEqual([]);
    press(button("Keep"));
    expect(text(document.body)).not.toContain("from the library? Projects keep their copies.");
    expect(sent).toEqual([]);
    expect(offered()).toEqual(LIBRARY);
  });

  // @req US-905, FR-1625
  it("removes it from the library on confirmation and keeps the copy of the project", () => {
    const { sent, receive } = open(two(), { effectLibrary: LIBRARY });
    sent.length = 0;
    libraryDelete("Chase");
    press(button("Delete from library"));
    expect(sent).toEqual([{ type: "DeleteEffectFromLibrary", name: "Chase", confirmed: true }]);
    receive({ effectLibrary: ["Rainbow"] });
    expect(offered()).toEqual(["Rainbow"]);
    expect(names("In this project")).toContain("More for Chase");
  });
});

describe("+ Add at a definition of the library", () => {
  // @req US-905, FR-1626
  it("copies it into the project, selects the copy and leaves the library", () => {
    const { sent, receive } = open(two(), { effectLibrary: LIBRARY });
    sent.length = 0;
    press(button("Add Rainbow from the library", tree()));
    expect(sent).toEqual([{ type: "CopyEffectFromLibrary", name: "Rainbow", to: "Rainbow" }]);
    receive({ show: withDefinitions(rainbow) });
    expect(heading()).toContain("Rainbow");
    expect(current()).toEqual([expect.stringMatching(/^Rainbow\s*0$/)]);
    expect(offered()).toEqual(LIBRARY);
    expect(messages.current?.text).toContain("Rainbow");
  });

  // @req US-905, FR-1626
  it("gives an equal name the next free one and names it in the message bar", () => {
    const { sent, receive } = open(two(), { effectLibrary: LIBRARY });
    sent.length = 0;
    press(button("Add Chase from the library", tree()));
    expect(sent).toEqual([{ type: "CopyEffectFromLibrary", name: "Chase", to: "Chase 2" }]);
    receive({ show: withDefinitions({ ...chase, name: "Chase 2" }) });
    expect(messages.current?.kind).toBe("confirm");
    expect(messages.current?.text).toContain("“Chase 2”");
    expect(heading()).toContain("Chase 2");
    expect(names("In this project")).toEqual(
      expect.arrayContaining(["More for Chase", "More for Chase 2"]),
    );
    expect(offered()).toEqual(LIBRARY);
  });
});

class FakeSocket {
  static last: FakeSocket;
  onopen: (() => void) | null = null;
  onmessage: ((event: { data: string }) => void) | null = null;
  onclose: (() => void) | null = null;
  sent: unknown[] = [];
  constructor(public url: string) {
    FakeSocket.last = this;
  }
  send(data: string) {
    this.sent.push(JSON.parse(data));
  }
  close() {}
}

async function settle() {
  flushSync();
  await vi.advanceTimersByTimeAsync(100);
  flushSync();
}
async function receive(message: object) {
  FakeSocket.last.onmessage?.({ data: JSON.stringify(message) });
  await settle();
}

/** The whole app on Effects, with the project and the library of the server. */
async function effectsOfTheApp() {
  vi.useFakeTimers();
  vi.stubGlobal("WebSocket", FakeSocket);
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  );
  vi.stubGlobal("innerWidth", 1440);
  vi.stubGlobal("innerHeight", 900);
  app = mount(App, { target: document.body });
  flushSync();
  window.dispatchEvent(new Event("resize"));
  FakeSocket.last.onopen?.();
  await receive({ type: "State", run: 1, seq: 1, state: state([]) });
  press(must(all('nav[aria-label="Screens"] button').find((b) => text(b) === "Effects")));
  await settle();
  await receive({ type: "EffectLibrary", names: LIBRARY });
}

describe("a refused change of the library or from it", () => {
  // @req US-905, FR-1626
  it("shows why + Add failed and selects nothing", async () => {
    await effectsOfTheApp();
    press(button("Add Rainbow from the library", tree()));
    await settle();
    await receive({ type: "Error", message: "the library file cannot be read" });
    expect(messages.current?.kind).toBe("error");
    expect(messages.current?.text).toContain("the library file cannot be read");
    expect(current()).toEqual(["All effects"]);
    expect(offered()).toEqual(LIBRARY);
    expect(names("In this project")).toEqual(
      expect.arrayContaining(["More for Chase", "More for Flat"]),
    );
    expect(names("In this project")).not.toContain("More for Rainbow");
  });

  // @req US-905, FR-1625
  it("shows why Delete failed and loses nothing", async () => {
    await effectsOfTheApp();
    click("Fold Chase", tree());
    libraryDelete("Rainbow");
    press(button("Delete from library"));
    await settle();
    await receive({ type: "Error", message: "the library cannot be written" });
    expect(messages.current?.kind).toBe("error");
    expect(messages.current?.text).toContain("the library cannot be written");
    expect(offered()).toEqual(LIBRARY);
    expect(current()).toEqual(["All effects"]);
    expect(names("In this project")).toEqual(
      expect.arrayContaining(["More for Chase", "More for Flat"]),
    );
  });
});
