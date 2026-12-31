// Deleting a group asks first for every use the server counts as a user of it.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, describe, expect, it } from "vitest";
import PatchTree from "../src/screens/setup/PatchTree.svelte";
import { deleteGroupQuestion, groupUsers } from "../src/lib/groups";
import { deleteGroupMessages } from "../src/lib/setup";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { Control } from "../src/protocol/Control";
import type { EffectInstance } from "../src/protocol/EffectInstance";
import type { Link } from "../src/protocol/Link";
import type { Master } from "../src/protocol/Master";
import type { State } from "../src/protocol/State";
import { click, text } from "./fixtures/dom";
import { show } from "./fixtures/show";

const onChannel: Link = { type: "GroupChannel", group: "Pars", channel: "Intensity" };

const control = (uses: Partial<Control>): Control => ({
  name: "Internal fader",
  label: "Front wash",
  kind: "Fader",
  x: 1,
  y: 1,
  w: 1,
  h: 1,
  ...uses,
});

const using = (...controls: Control[]) =>
  show({
    layouts: [{ name: "Desk", columns: 8, rows: 6, pages: [{ name: "Show", controls }] }],
  });

const asks = {
  question: "Group “Pars” is used by Front wash. Delete it anyway?",
  messages: [],
};

const uses: [string, Partial<Control>][] = [
  ["a link to a group channel", { link: onChannel }],
  ["a target on a group channel", { targets: [onChannel] }],
  ["a link row on a group channel", { rows: [{ target: onChannel, drive: { to: "Value" } }] }],
  [
    "a link row on an attribute of the group",
    {
      rows: [
        {
          target: { type: "Attribute", attribute: "Intensity", group: "Pars" },
          drive: { to: "Attribute", attribute: "Intensity" },
        },
      ],
    },
  ],
  [
    "a link row on the group itself",
    {
      rows: [
        {
          target: { type: "Group", name: "Pars" },
          drive: { to: "Attribute", attribute: "Intensity" },
        },
      ],
    },
  ],
  [
    "a press action that sets a group channel",
    { kind: "Button", press: [{ type: "SetChannel", target: onChannel, level: 50 }] },
  ],
  [
    "a release action that sets a group channel",
    { kind: "Button", release: [{ type: "SetChannel", target: onChannel, level: 0 }] },
  ],
  ["a display of the group", { kind: "FixtureColours", display: { group: "Pars" } }],
  [
    "a meter on a group channel",
    {
      kind: "LevelMeter",
      display: { meters: [{ type: "GroupChannel", group: "Pars", channel: "Intensity" }] },
    },
  ],
];

describe("deleting a group used by a control", () => {
  // @req FR-056, FR-532, FR-396
  it.each(uses)("asks with the Live label for %s", (_, use) => {
    expect(deleteGroupMessages(using(control(use)), "Pars", false)).toEqual(asks);
  });

  // @req FR-056, FR-532, FR-396
  it("asks for a press action that flashes the group", () => {
    const flash = control({ kind: "Button", press: [{ type: "FlashGroup", group: "Pars" }] });
    expect(deleteGroupMessages(using(flash), "Pars", false)).toEqual(asks);
  });

  // @req FR-056, FR-532
  it("deletes a group nobody uses at once", () => {
    expect(deleteGroupMessages(using(control({})), "Pars", false)).toEqual({
      question: null,
      messages: [{ type: "DeleteGroup", name: "Pars", confirmed: true }],
    });
  });

  // @req FR-056, FR-396
  it("names a control that uses the group twice once", () => {
    const twice = control({
      link: { type: "Group", name: "Pars" },
      targets: [onChannel],
      rows: [{ target: onChannel, drive: { to: "Value" } }],
    });
    expect(deleteGroupMessages(using(twice), "Pars", false)).toEqual(asks);
  });

  // @req FR-056, FR-532
  it("does not count uses of another group", () => {
    const other: Link = { type: "GroupChannel", group: "Spots", channel: "Intensity" };
    const state = using(
      control({
        link: other,
        targets: [other],
        rows: [{ target: other, drive: { to: "Value" } }],
        press: [{ type: "SetChannel", target: other, level: 50 }],
      }),
      control({
        name: "Meter",
        kind: "FixtureColours",
        display: {
          group: "Spots",
          meters: [{ type: "GroupChannel", group: "Spots", channel: "Intensity" }],
        },
      }),
    );
    expect(deleteGroupMessages(state, "Pars", false).question).toBeNull();
  });
});

const master = (
  input: Master["input"],
  target: Master["target"] = { type: "Group", group: "Pars" },
  attribute: Master["attribute"] = "Intensity",
): Master => ({ input, target, attribute });

const byControl = (name: string): Master["input"] => ({ from: "Control", control: name });

const byEffect = (instance: string): Master["input"] => ({
  from: "Output",
  instance,
  output: "Level",
});

const effect = (name: string, group: string): EffectInstance => ({
  name,
  definition: "Ramp",
  targets: [{ type: "Group", group }],
});

const dim = control({ name: "Dim", label: "Front dim" });

describe("deleting a group that a master dims", () => {
  // Connected in another order than the controls have on the page, the
  // first of them with two attributes.
  const masters = [
    master(byEffect("Beat")),
    master(byControl("Internal fader")),
    master(byControl("Dim")),
    master(byControl("Dim"), undefined, "Red"),
  ];
  const instances = [effect("Beat", "Spots")];
  const state = show({
    ...using(dim, control({})),
    masters,
    effects: { instances } as unknown as State["effects"],
  });
  const question = "Group “Pars” is used by Front dim, Front wash, Beat. Delete it anyway?";

  // @req US-024, FR-056, FR-1603
  it("names the controls in layout order, then the effects, each once", () => {
    expect(groupUsers("Pars", state.layouts, instances, masters)).toEqual([
      "Front dim",
      "Front wash",
      "Beat",
    ]);
    expect(deleteGroupQuestion("Pars", state.layouts, instances, masters)).toBe(question);
  });

  // @req US-024, FR-056, FR-1603
  it("sends nothing before the confirmation", () => {
    expect(deleteGroupMessages(state, "Pars", false)).toEqual({ question, messages: [] });
    expect(deleteGroupMessages(state, "Pars", true).messages).toEqual([
      { type: "DeleteGroup", name: "Pars", confirmed: true },
    ]);
  });

  // @req FR-056, FR-1603
  it("names a user that also has a row or a target on the group once", () => {
    const rowed = control({ rows: [{ target: onChannel, drive: { to: "Value" } }] });
    const both = show({
      ...using(rowed),
      masters: [
        master(byControl("Internal fader"), undefined, "Red"),
        master(byEffect("Beat"), undefined, "Red"),
      ],
      effects: { instances: [effect("Beat", "Pars")] } as unknown as State["effects"],
    });
    expect(deleteGroupMessages(both, "Pars", false).question).toBe(
      "Group “Pars” is used by Front wash, Beat. Delete it anyway?",
    );
  });

  // @req FR-056, FR-1603
  it("does not count masters of fixtures or other groups, nor group faders", () => {
    const others = show({
      ...using(control({})),
      masters: [
        master(byControl("Internal fader"), { type: "Fixture", fixture: 1 }),
        master(byEffect("Beat"), { type: "Group", group: "Spots" }),
        master({ from: "GroupChannel", group: "Spots", channel: "Intensity" }),
      ],
      effects: { instances: [effect("Beat", "Spots")] } as unknown as State["effects"],
    });
    expect(deleteGroupMessages(others, "Pars", false).question).toBeNull();
  });
});

let mounted: ReturnType<typeof mount> | undefined;

afterEach(async () => {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = "";
});

describe("deleting a group from the patch tree", () => {
  // @req FR-056, FR-532, FR-396
  it("names the fader on a group channel and sends nothing before the confirmation", () => {
    const sent: ClientMessage[] = [];
    mounted = mount(PatchTree, {
      target: document.body,
      props: {
        show: using(control({ link: onChannel })),
        selection: [],
        select: () => {},
        send: (m: ClientMessage) => sent.push(m),
        onmode: () => {},
      },
    });
    flushSync();
    click("Menu of Pars");
    click("Delete Pars");
    expect(text(document.body)).toContain(asks.question);
    expect(sent).toEqual([]);
    click("Delete");
    expect(sent).toEqual([{ type: "DeleteGroup", name: "Pars", confirmed: true }]);
  });

  // @req US-024, FR-056, FR-1603
  it("asks for a group that only a master uses", () => {
    const sent: ClientMessage[] = [];
    mounted = mount(PatchTree, {
      target: document.body,
      props: {
        show: show({ ...using(control({})), masters: [master(byControl("Internal fader"))] }),
        selection: [],
        select: () => {},
        send: (m: ClientMessage) => sent.push(m),
        onmode: () => {},
      },
    });
    flushSync();
    click("Menu of Pars");
    click("Delete Pars");
    expect(text(document.body)).toContain(asks.question);
    expect(sent).toEqual([]);
    click("Delete");
    expect(sent).toEqual([{ type: "DeleteGroup", name: "Pars", confirmed: true }]);
  });
});
