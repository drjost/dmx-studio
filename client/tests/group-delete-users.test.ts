// Deleting a group asks first for every use the server counts as a user of it.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, describe, expect, it } from "vitest";
import PatchTree from "../src/screens/setup/PatchTree.svelte";
import { deleteGroupMessages } from "../src/lib/setup";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { Control } from "../src/protocol/Control";
import type { Link } from "../src/protocol/Link";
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
});
