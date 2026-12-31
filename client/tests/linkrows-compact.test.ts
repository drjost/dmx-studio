import { flushSync, mount, unmount } from "svelte";
import { afterEach, describe, expect, it } from "vitest";
import LinkRows from "../src/components/LinkRows.svelte";
import source from "../src/components/LinkRows.svelte?raw";
import type { Control } from "../src/protocol/Control";
import type { LinkRow } from "../src/protocol/LinkRow";
import type { State } from "../src/protocol/State";
import { must, text } from "./fixtures/dom";
import { liveProps } from "./fixtures/props.svelte";
import { show } from "./fixtures/show";

let mounted: ReturnType<typeof mount> | undefined;
afterEach(async () => {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = "";
});

function render(rows: LinkRow[], kind: Control["kind"] = "Fader") {
  const control: Control = { name: "Level", kind, x: 1, y: 1, w: 1, h: 2, rows };
  mounted = mount(LinkRows, {
    target: document.body,
    props: {
      layout: { name: "Desk", columns: 8, rows: 6, pages: [] },
      control,
      show: show(),
      list: rows[0]?.target.type === "Effect" ? "effects" : "fixtures",
      send: () => undefined,
    },
  });
  flushSync();
  return must(document.querySelector<HTMLElement>(".target"));
}

describe("link rows in the 340 px panel", () => {
  // @req US-873, US-891, FR-1592
  it("keeps system choices, amount and icon actions on one line", () => {
    const target = { type: "Group", name: "Pars" } as const;
    const group = render([
      { target, drive: { to: "Attribute", attribute: "Intensity" }, send: 75 },
    ]);
    const line = must(group.querySelector<HTMLElement>(".line"));
    expect(must(line.querySelector<HTMLSelectElement>(".drive")).selectedOptions[0]?.text).toBe(
      "Intensity",
    );
    expect(line.textContent).not.toContain("send");
    expect(must(line.querySelector<HTMLInputElement>(".send input")).value).toBe("75");
    expect(must(line.querySelector<HTMLElement>(".send")).textContent).toContain("%");
    expect(must(line.querySelector<HTMLElement>(".send")).title).toBe("Send amount");
    const actions = [...line.querySelectorAll<HTMLButtonElement>("button")];
    expect(actions.map((button) => button.textContent?.trim())).toEqual(["⧉", "×"]);
    expect(actions.map((button) => button.title)).toEqual(["Duplicate", "Remove"]);
    expect(actions.map((button) => button.getAttribute("aria-label"))).toEqual([
      "Duplicate Pars · Intensity",
      "Remove Pars · Intensity",
    ]);
    expect(source).toMatch(/\.line \{[^}]*flex-wrap: nowrap;/);
    expect(source).toMatch(/\.head \{[^}]*white-space: nowrap;/);
    // "100" is cut to "1" when the spin buttons keep their room in a 32 px field.
    expect(source).toMatch(/\.send input \{[^}]*appearance: textfield;/);
    expect(source).toMatch(/\.send input::-webkit-inner-spin-button/);
  });

  // @req US-873, FR-1530
  it("shows Channel value in full without a send amount", () => {
    const target = { type: "Group", name: "Pars" } as const;
    const group = render([{ target, drive: { to: "ChannelValue" } }]);
    const line = must(group.querySelector<HTMLElement>(".line"));
    expect(must(line.querySelector<HTMLSelectElement>(".drive")).selectedOptions[0]?.text).toBe(
      "Channel value",
    );
    expect(line.querySelector(".send")).toBeNull();
  });

  // @req US-873, FR-1530
  it("shortens an operator name and keeps its full text in tooltips", () => {
    const name = "Centre tilt of the big circle";
    const target = { type: "Effect", name: "Circle effect with a long name" } as const;
    const group = render([{ target, drive: { to: "Input", name } }], "Knob");
    const drive = must(group.querySelector<HTMLSelectElement>(".drive"));
    expect(drive.selectedOptions[0]?.text).toContain("…");
    expect(drive.title).toContain(name);
    const head = must(group.querySelector<HTMLElement>(".head strong"));
    expect(head.title).toBe(target.name);
    expect(source).toMatch(/\.drive \{[^}]*min-width: 0;/);
  });
});

describe("the source a row takes the place of", () => {
  /** Puts a row on the input "Rate", which a fader with this label fed, and reads the note. */
  function note(label: string, ...others: Control[]) {
    const rows: LinkRow[] = [
      { target: { type: "Effect", name: "Circle" }, drive: { to: "Speed" } },
    ];
    const control: Control = { name: "Level", kind: "Fader", x: 1, y: 1, w: 1, h: 2, rows };
    const fed: Control = { name: "Chase", label, kind: "Fader", x: 2, y: 1, w: 1, h: 2 };
    const layout = {
      name: "Desk",
      columns: 8,
      rows: 6,
      pages: [{ name: "A", controls: [control, fed, ...others] }],
    };
    const effects = {
      definitions: [
        {
          name: "Move",
          outputs: [],
          inputs: [{ name: "Rate", kind: { type: "Dmx8" }, default: 0 }],
          steps: [],
        },
      ],
      instances: [
        {
          name: "Circle",
          definition: "Move",
          targets: [],
          inputs: { Rate: { from: "Control", control: "Chase" } },
        },
      ],
    } as unknown as NonNullable<State["effects"]>;
    const sent: unknown[] = [];
    const props = liveProps({
      layout,
      control,
      show: show({ layouts: [layout], effects } as unknown as Partial<State>),
      list: "effects" as const,
      send: (m: unknown) => void sent.push(m),
    });
    mounted = mount(LinkRows, { target: document.body, props });
    flushSync();
    const select = must(document.querySelector<HTMLSelectElement>("select.drive"));
    select.value = must([...select.options].find((o) => o.text.includes("Rate"))).value;
    select.dispatchEvent(new Event("change", { bubbles: true }));
    // The server answers with the changed row.
    const { row } = must(sent[0] as { row: LinkRow } | undefined);
    props.control = { ...control, rows: [row] };
    flushSync();
    return text(document.querySelector(".note"));
  }

  // @req FR-1232, FR-396
  it("names the fader that fed the input by its Live label", () => {
    expect(note("Chase speed")).toBe("Takes the place of: control Chase speed");
  });

  // @req FR-1232, FR-396
  it("names it by its internal name where the label is blank", () => {
    expect(note("")).toBe("Takes the place of: control Chase");
  });

  // @req FR-1232, FR-396
  it("adds the internal name where another control shows the same label", () => {
    const other: Control = { name: "Wash", label: "Speed", kind: "Fader", x: 3, y: 1, w: 1, h: 2 };
    expect(note("Speed", other)).toBe("Takes the place of: control Speed (Chase)");
  });
});
