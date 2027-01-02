// Settings and Projects on the phone (US-680, US-681; ADR-0135).
import { flushSync, mount, unmount } from "svelte";
import { SvelteMap } from "svelte/reactivity";
import { afterEach, describe, expect, it, vi } from "vitest";
import appRaw from "../src/App.svelte?raw";
import phoneCss from "../src/phone/phone.css?raw";
import { drawnWide, phoneBack, phoneHeader } from "../src/lib/phone";
import { SETTINGS_SECTIONS, settingsSection, settingsState } from "../src/lib/phonesettings";
import { OUTPUT_TARGET } from "../src/lib/shell";
import PhoneMore from "../src/phone/PhoneMore.svelte";
import PhoneProjects from "../src/phone/PhoneProjects.svelte";
import PhoneSettings from "../src/phone/PhoneSettings.svelte";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { ProjectRow } from "../src/protocol/ProjectRow";
import SettingsScreen from "../src/screens/SettingsScreen.svelte";
import type { ScreenContext } from "../src/screens/context";
import { show } from "./fixtures/show";

let view: object | undefined;
let sent: ClientMessage[] = [];
let opened: [string, string | undefined][] = [];

const row = (name: string, patch: Partial<ProjectRow> = {}): ProjectRow => ({
  name,
  stored: true,
  file: null,
  newer: null,
  ...patch,
});

function context(patch: Partial<ScreenContext> = {}): ScreenContext {
  return {
    show: show({
      project: "Club",
      universes: [
        { universe: 1, route: { protocol: "ArtNet", target: "10.0.0.9", port_address: 0 } },
        { universe: 2, route: null },
      ].map((u) => ({ ...u, values: [], set_channels: [] })) as never,
      mix_defaults: {
        intensity: "Highest",
        colour: "Latest",
        position: "Latest",
        beam: "Latest",
        other: "Latest",
      },
    }),
    selection: [],
    connected: true,
    layout: "phone",
    section: undefined,
    master: {
      status: { type: "Master", master: true, fallback_in_ms: null },
      previous: null,
    },
    nodes: {
      nodes: [
        {
          id: { kind: "Address", address: "10.0.0.9" },
          name: "Stage left",
          address: "10.0.0.9",
          port_addresses: [0],
          reachable: false,
          round_trip_ms: null,
          new: true,
        },
      ],
      warnings: [{ universe: 1, warning: "NoReachableNode" }],
      ping_available: false,
    },
    network: {
      status: {
        settings: { web_port: 8080, output_address: null },
        trial: null,
        addresses: [],
        host_name: "dmx",
        reverted: false,
      },
      at: 0,
      unreachable: false,
    },
    midi: {
      router: { attached: false, devices: () => [], last: null, assigning: null },
      version: 0,
    },
    projects: {
      projects: [
        row("Club"),
        row("Open air", { file: "open-air.json" }),
        row("Tour", { stored: false, file: "tour.json" }),
      ],
      active: "Club",
      switch_fade_ms: 3000,
    },
    send: (m: ClientMessage) => sent.push(m),
    open: (v: string, s?: string) => opened.push([v, s]),
    ...patch,
  } as unknown as ScreenContext;
}

const text = () => document.body.textContent.replace(/\s+/g, " ");
const button = (name: string) =>
  [...document.querySelectorAll<HTMLElement>("button, a.button")].find(
    (b) => (b.getAttribute("aria-label") ?? b.textContent).trim() === name,
  );
const press = (name: string) => {
  const b = button(name);
  if (!b) throw new Error(`no button "${name}"`);
  b.click();
  flushSync();
};
function settings(section?: string) {
  view = mount(PhoneSettings, { target: document.body, props: { ctx: context({ section }) } });
  flushSync();
}
function projects() {
  view = mount(PhoneProjects, { target: document.body, props: { ctx: context() } });
  flushSync();
  sent = [];
}

afterEach(() => {
  if (view) void unmount(view);
  view = undefined;
  document.body.innerHTML = "";
  sent = [];
  opened = [];
  vi.restoreAllMocks();
});

describe("Wide Settings navigation", () => {
  // @req FR-526, FR-1017, FR-1416, FR-1481
  it("scrolls on section changes and leaves manual scrolling alone on live updates", () => {
    const targets: string[] = [];
    const original = Object.getOwnPropertyDescriptor(Element.prototype, "scrollIntoView");
    Element.prototype.scrollIntoView = function () {
      targets.push(this.id);
    };
    try {
      const current = new SvelteMap<string, ScreenContext>();
      const update = (section?: string) => {
        current.set("ctx", context({ section, layout: "wide" }));
        flushSync();
      };
      update(OUTPUT_TARGET.section);
      view = mount(SettingsScreen, {
        target: document.body,
        props: {
          get ctx() {
            const ctx = current.get("ctx");
            if (!ctx) throw new Error("Missing Settings context");
            return ctx;
          },
        },
      });
      flushSync();
      expect(targets).toEqual(["output"]);
      update(OUTPUT_TARGET.section);
      expect.soft(targets).toEqual(["output"]);
      for (const section of ["Network", "Mix", "Master", "Universes", undefined, "Output"]) {
        targets.length = 0;
        update(section);
        const expected = section ? [section.toLowerCase()] : [];
        expect.soft(targets).toEqual(expected);
        update(section);
        expect.soft(targets).toEqual(expected);
      }
    } finally {
      if (original) Object.defineProperty(Element.prototype, "scrollIntoView", original);
      else Reflect.deleteProperty(Element.prototype, "scrollIntoView");
    }
  });
});

describe("Settings on the phone", () => {
  // @req US-680, FR-1200
  it("lists every section in the order of the wide layout, each with its state", () => {
    settings();
    const rows = [...document.querySelectorAll(".sections button")];
    expect(rows.map((r) => r.querySelector(".name")?.textContent)).toEqual([
      "Output",
      "Master device",
      "Universes",
      "Fallback Wi-Fi",
      "Mix defaults",
      "Scenes",
      "Nodes",
      "Network",
      "MIDI",
      "Performance",
      "About",
    ]);
    for (const r of rows) expect(r.querySelector(".sub")?.textContent.trim()).not.toBe("");
  });

  // A section added to the wide layout only would be missing on the phone.
  // @req FR-1200, FR-1202
  it("has a row for every heading of the wide layout, in its order", () => {
    view = mount(SettingsScreen, { target: document.body, props: { ctx: context() } });
    const headings = [...document.querySelectorAll("h2")].map((h) => h.textContent.trim());
    expect(SETTINGS_SECTIONS.map((s) => s.name)).toEqual(headings);
  });

  // @req FR-1200
  it("says the state of a section in one line", () => {
    const ctx = context();
    expect(settingsState("Output", ctx)).toBe("On · 1 universe");
    expect(settingsState("Master", ctx)).toBe("This device is the master device");
    expect(settingsState("Universes", ctx)).toBe("1 sent · ⚠ 1 warning");
    expect(settingsState("Mix", ctx)).toBe("Intensity: Highest wins");
    expect(settingsState("Scenes", ctx)).toBe("Buttons may not save scenes");
    expect(settingsState("Nodes", ctx)).toBe("1 node · 1 not reachable · 1 new");
    expect(settingsState("Network", ctx)).toBe("dmx.local · port 8080");
    expect(settingsState("Midi", ctx)).toBe("Not used on this device");
  });

  // @req US-680, FR-1200
  it("opens a section as a page of its own", () => {
    settings();
    [...document.querySelectorAll<HTMLElement>(".sections button")]
      .find((b) => b.textContent.includes("Network"))
      ?.click();
    expect(opened).toEqual([["Settings", "Network"]]);
  });

  // @req US-680, FR-1202
  it.each([
    ["Output", ["DMX output on"], []],
    ["Master", ["Set", "Off", "Prepare the nodes"], ["Universes"]],
    ["Universes", ["U1", "not sent"], ["Fallback Wi-Fi"]],
    ["Wifi", ["Set password"], ["Universes"]],
    ["Mix", ["Colour"], ["Network"]],
    ["Scenes", ["Buttons may save scenes"], ["Nodes"]],
    ["Nodes", ["Confirm", "Add node"], ["Network"]],
    ["Network", ["Rename", "Apply", "Web port"], ["Nodes"]],
    ["Midi", ["Use MIDI on this device"], ["Nodes"]],
    ["About", ["MIT, copyright drjost"], ["Network"]],
  ])("shows the controls of the section %s and no other section", (section, has, not) => {
    settings(section);
    for (const t of has) expect(text()).toContain(t);
    const headings = [...document.querySelectorAll("h2")].map((h) => h.textContent);
    expect(headings).toHaveLength(1);
    for (const t of not) expect(headings).not.toContain(t);
  });

  // @req US-680, FR-1202
  it("shows the warning of a universe and switches the output", () => {
    settings("Universes");
    expect(document.querySelector(".warning")?.textContent).toMatch(/⚠ \S+/);
    void unmount(view as object);
    settings("Output");
    press("DMX output on");
    expect(sent).toEqual([{ type: "SetOutputEnabled", enabled: false }]);
  });

  // @req US-680, FR-1203
  it("opens the page Output from the output state in the header", () => {
    expect(settingsSection(OUTPUT_TARGET.section)).toBe("Output");
    expect(appRaw).toContain("open(OUTPUT_TARGET.view, OUTPUT_TARGET.section)");
    expect(settingsSection("anything else")).toBeUndefined();
    expect(settingsSection(undefined)).toBeUndefined();
  });

  // @req US-680, FR-1204
  it("edits a universe in a sheet that stays between the header and the masters", () => {
    settings("Universes");
    document.querySelector<HTMLElement>(".universes button")?.click();
    flushSync();
    expect(document.querySelector("[role=dialog]")?.textContent).toContain("Universe 1");
    const sheet = /\.phonepage \.sheet \{([^}]*)\}/.exec(phoneCss)?.[1] ?? "";
    expect(sheet).toContain("var(--sheet-bottom, 0px)");
  });
});

describe("the way back from More", () => {
  // @req US-680, FR-1208
  it("goes from a section to the list of sections and from there to More", () => {
    expect(phoneBack("Settings", "Network")).toEqual({ more: "Settings", section: undefined });
    expect(phoneBack("Settings", undefined)).toEqual({ more: undefined, section: undefined });
    expect(phoneBack("Page editor", undefined)).toEqual({ more: undefined, section: undefined });
  });

  // @req FR-1208
  it("titles a view with the name that was tapped and the show beside it", () => {
    const head = (item: Parameters<typeof phoneHeader>[3], section?: string) =>
      phoneHeader("More", "", "Club", item, section).title;
    expect(head("Page editor")).toBe("Page editor");
    expect(head("Fixture library")).toBe("Patch from the library");
    expect(head("Settings")).toBe("Settings");
    expect(head("Settings", "Wifi")).toBe("Fallback Wi-Fi");
    expect(phoneHeader("More", "", "Club", "Projects").subtitle).toBe("Club");
  });

  // @req FR-1208, FR-1633
  it("shows Back in the subheading of a phone view opened from the menu", () => {
    expect(appRaw).toMatch(
      /\{#if phoned && phoneMore\}\s*<div class="subhead">[\s\S]{0,200}aria-label="Back"/,
    );
  });

  // @req FR-1201, FR-511
  it("marks only the views that are drawn wide", () => {
    expect(drawnWide("Settings")).toBe(false);
    expect(drawnWide("Projects")).toBe(false);
    view = mount(PhoneMore, { target: document.body, props: { open: () => {} } });
    const wide = [...document.querySelectorAll(".card")]
      .filter((c) => c.querySelector(".wide"))
      .map((c) => c.querySelector(".name")?.textContent);
    expect(wide).toEqual(["Page editor", "Patch from the library"]);
  });
});

describe("Projects on the phone", () => {
  // @req US-681, FR-1205
  it("lists projects and files and marks the active one", () => {
    projects();
    const rows = [...document.querySelectorAll(".projects button")];
    expect(rows.map((r) => r.querySelector("strong")?.textContent)).toEqual([
      "Club",
      "Open air",
      "Tour",
    ]);
    expect(rows[0]?.textContent).toContain("active");
    expect(rows[1]?.textContent).toContain("file open-air.json");
    expect(rows[2]?.textContent).toContain("file only");
  });

  // @req US-681, FR-1206
  it("offers the actions of the row in a sheet, Delete last", () => {
    projects();
    press("Open air, actions");
    const sheet = document.querySelector("[role=dialog]");
    const names = [...(sheet?.querySelectorAll(".rowactions button, .rowactions a") ?? [])];
    expect(names.map((b) => b.textContent.trim())).toEqual([
      "Switch",
      "Import file",
      "Export",
      "Rename",
      "Delete",
    ]);
  });

  // @req US-681, FR-1206
  it("offers neither Switch nor Delete for the active project, and only Import for a file", () => {
    projects();
    press("Club, actions");
    expect(button("Switch")).toBeUndefined();
    expect(button("Delete")).toBeUndefined();
    press("Close");
    press("Tour, actions");
    expect(button("Import file")).toBeDefined();
    expect(button("Rename")).toBeUndefined();
  });

  // @req US-681, FR-1206
  it("asks before switching and deleting, and stays when the answer is no", () => {
    projects();
    const asked = () => document.querySelector<HTMLElement>('[role="alertdialog"]');
    const answer = (name: string) => {
      const found = [...(asked()?.querySelectorAll("button") ?? [])].find(
        (b) => b.textContent?.trim() === name,
      );
      if (!found) throw new Error(`no answer "${name}"`);
      found.click();
      flushSync();
    };
    press("Open air, actions");
    press("Switch");
    expect(asked()?.textContent).toContain("Open air");
    answer("Cancel");
    press("Delete");
    expect(asked()?.textContent).toContain("Open air");
    answer("Cancel");
    expect(sent).toEqual([]);
    press("Switch");
    answer("Switch");
    expect(sent).toEqual([{ type: "SwitchProject", name: "Open air" }]);
    expect(document.querySelector("[role=dialog]")).toBeNull();
  });

  // @req US-681, FR-1206
  it("asks for the outputs and for copy or replace when a file is imported", () => {
    projects();
    press("Open air, actions");
    press("Import file");
    const sheet = document.querySelector("[role=dialog]");
    expect(sheet?.textContent).toContain("those of the active project");
    expect(sheet?.textContent).toContain("add as a copy");
    press("Import");
    expect(sent).toEqual([
      { type: "ImportProject", file_name: "open-air.json", outputs: "FromFile", on_clash: "Copy" },
    ]);
    expect(document.querySelector("[role=dialog]")).toBeNull();
  });

  // @req US-681, FR-1207
  it("offers upload, a new project, the fade time and the library below the list", () => {
    projects();
    const list = document.querySelector(".projects");
    for (const t of [
      "Upload a project file",
      "New project",
      "Switch fade",
      "Add to fixture library",
    ]) {
      expect(text()).toContain(t);
    }
    const tools = document.querySelector(".tools");
    expect(list && tools && list.compareDocumentPosition(tools) & 4).toBe(4);
    press("Refresh list");
    expect(sent).toEqual([{ type: "ListProjects" }]);
  });
});

describe("the masters under a sheet", () => {
  // @req FR-503, FR-1204
  it("reserves the measured height of the masters bar for sheets", () => {
    expect(appRaw).toContain("bind:offsetHeight={mastersHeight}");
    expect(appRaw).toMatch(/style:--masters-h=\{placed\.masters === "bar" && mastersHeight/);
  });
});

describe("the width of the phone", () => {
  // @req FR-1201
  it("puts fields below each other and lets long text wrap", () => {
    for (const View of [PhoneSettings, PhoneProjects]) {
      view = mount(View, { target: document.body, props: { ctx: context() } });
      flushSync();
      expect(document.querySelector(".phonepage")).not.toBeNull();
      void unmount(view);
      view = undefined;
    }
    expect(phoneCss).toMatch(
      /\.phonepage :is\(form, \.tools\) \{[^}]*grid-template-columns: minmax\(0, 1fr\);/,
    );
    expect(phoneCss).toMatch(/\.phonepage \.meta[^{]*\{[^}]*white-space: normal;/);
  });
});
