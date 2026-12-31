// "Add demo venue" in Projects, on the wide layout and the phone (FR-1631).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { messages, states } from "../src/lib/messages.svelte";
import { addDemoMessage } from "../src/lib/projects";
import PhoneProjects from "../src/phone/PhoneProjects.svelte";
import Projects from "../src/Projects.svelte";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { ScreenContext } from "../src/screens/context";
import { click } from "./fixtures/dom";
import { liveProps } from "./fixtures/props.svelte";
import { show } from "./fixtures/show";

let view: object | undefined;
let sent: ClientMessage[] = [];

const projects = { type: "Projects" as const, projects: [], active: "Club", switch_fade_ms: 3000 };
const send = (message: ClientMessage) => sent.push(message);

const layouts = {
  "the wide layout": () =>
    mount(Projects, {
      target: document.body,
      props: { show: show({ project: "Club" }), projects, send },
    }),
  "the phone": () =>
    mount(PhoneProjects, {
      target: document.body,
      props: {
        ctx: { show: show({ project: "Club" }), projects, send } as unknown as ScreenContext,
      },
    }),
};

afterEach(() => {
  if (view) void unmount(view);
  view = undefined;
  document.body.innerHTML = "";
  sent = [];
});

describe("adding the demo venue", () => {
  // @req FR-1631, US-909
  it("asks for it with a message without fields", () => {
    expect(addDemoMessage()).toEqual({ type: "AddDemoProject" });
  });

  // @req FR-1631, US-909
  it.each(Object.entries(layouts))("is offered on %s and sent once per press", (_, open) => {
    view = open();
    flushSync();
    sent = [];
    const buttons = [...document.querySelectorAll("button")].filter(
      (b) => b.textContent.trim() === "Add demo venue",
    );
    expect(buttons).toHaveLength(1);

    buttons[0]?.click();
    flushSync();

    expect(sent).toEqual([{ type: "AddDemoProject" }]);
  });
});

describe("confirming the demo venue", () => {
  const list = (...names: string[]) => ({
    ...projects,
    projects: names.map((name) => ({ name, stored: true, file: null, newer: null })),
  });

  beforeEach(() => {
    sessionStorage.clear();
    messages.reset();
  });
  afterEach(() => {
    messages.reset();
    vi.useRealTimers();
  });

  /** Projects with a list that the server replaces. */
  function open(phone: boolean, ...names: string[]) {
    const ctx = liveProps({ show: show({ project: "Club" }), projects: list(...names), send });
    view = phone
      ? mount(PhoneProjects, {
          target: document.body,
          props: { ctx: ctx as unknown as ScreenContext },
        })
      : mount(Projects, { target: document.body, props: ctx });
    flushSync();
    return (...next: string[]) => {
      ctx.projects = list(...next);
      flushSync();
    };
  }
  const confirmed = () =>
    [...messages.history.earlier, messages.current]
      .filter((m) => m?.kind === "confirm")
      .map((m) => m?.text);

  // @req FR-1615, FR-1631, US-909
  it.each([
    ["the wide layout", false],
    ["the phone", true],
  ])("confirms the new copy by its name on %s, for 4 seconds and once", (_, phone) => {
    vi.useFakeTimers();
    const server = open(phone, "Club", "Demo Venue");
    click("Add demo venue");
    expect(messages.current).toBeNull();
    server("Club", "Demo Venue", "Demo Venue 2");
    expect(messages.current).toMatchObject({
      kind: "confirm",
      text: "Project “Demo Venue 2” added.",
    });
    vi.advanceTimersByTime(4000);
    expect(messages.current).toBeNull();
    server("Club", "Demo Venue", "Demo Venue 2", "Demo Venue 3");
    expect(confirmed()).toEqual(["Project “Demo Venue 2” added."]);
  });

  // @req FR-1615, FR-1631
  it("waits on through a list that says the same again", () => {
    const server = open(false, "Club");
    click("Add demo venue");
    server("Club");
    server("Club", "Demo Venue");
    expect(confirmed()).toEqual(["Project “Demo Venue” added."]);
  });

  // @req FR-1615, FR-1631
  it("says nothing of a demo venue that another device added", () => {
    const server = open(false, "Club");
    server("Club", "Demo Venue");
    expect(confirmed()).toEqual([]);
  });

  // @req FR-1615, FR-1631
  it.each([
    ["adds another project", ["Club", "Demo Venue", "Gala"]],
    ["removes a project", ["Demo Venue"]],
  ])("stops waiting at a list that %s", (_, next) => {
    const server = open(false, "Club", "Demo Venue");
    click("Add demo venue");
    server(...next);
    server(...next, "Demo Venue 2");
    expect(confirmed()).toEqual([]);
  });

  // @req FR-1615, FR-1631
  it("confirms nothing while the connection is lost", () => {
    const server = open(false, "Club");
    messages.setStates(states(show({ fixtures: [], universes: [] }), "outdated"));
    click("Add demo venue");
    server("Club", "Demo Venue");
    expect(confirmed()).toEqual([]);
  });
});
