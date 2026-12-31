// "Add demo venue" in Projects, on the wide layout and the phone (FR-1631).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, describe, expect, it } from "vitest";
import { addDemoMessage } from "../src/lib/projects";
import PhoneProjects from "../src/phone/PhoneProjects.svelte";
import Projects from "../src/Projects.svelte";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { ScreenContext } from "../src/screens/context";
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
