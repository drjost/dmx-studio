import { describe, expect, it } from "vitest";
import {
  applyTargets,
  buildTree,
  coveredBy,
  exitPicker,
  expandedFor,
  filterTree,
  flatEntries,
  linkKey,
  navigate,
  openAll,
  summaryOf,
  tickAll,
  visibleRows,
} from "../src/lib/targetpicker";
import { keepSendsFor, setSend } from "../src/lib/linking";
import type { Link } from "../src/protocol/Link";
import type { State } from "../src/protocol/State";
import { at, fixture, show } from "./fixtures/show";

const pars: Link = { type: "Group", name: "Pars" };
const spots: Link = { type: "Group", name: "Spots" };
const par1: Link = { type: "Fixture", fixture: 1 };

function withExtras(): State {
  return show({
    fixtures: [...show().fixtures, fixture(5, "Haze", ["Intensity", "Intensity"], 40)],
    groups: [...show().groups, { name: "All", fixtures: [1, 2, 3, 4] }],
  });
}

describe("the target picker tree", () => {
  // @req US-169, FR-427
  it("lists groups with their fixtures, the rest and everything, with counts and addresses", () => {
    const sections = buildTree(withExtras());
    expect(sections.map((s) => s.title)).toEqual(["Groups", "Not in a group", "Everything"]);
    const group = at(at(sections, 0).nodes, 0);
    expect(group.label).toBe("Pars");
    expect(group.detail).toBe("2 fixtures");
    const fx = at(group.children, 0);
    expect(fx.label).toBe("Par 2");
    expect(fx.detail).toBe("Par · U1 · 5–9");
    expect(at(fx.children, 0).detail).toBe("U1 · 5 · Intensity");
    expect(at(at(sections, 1).nodes, 0).label).toBe("Haze");
    expect(at(at(sections, 2).nodes, 0).label).toBe("All");
  });

  // @req US-169, FR-427
  it("leaves Everything out without a group All and lists group channels first", () => {
    const sections = buildTree(show());
    expect(sections.map((s) => s.title)).toEqual(["Groups"]);
  });

  // @req US-169, FR-428
  it("keeps only matches and what is above them, open", () => {
    const sections = filterTree(buildTree(show()), "PAN");
    const titles = sections.flatMap((s) => s.nodes.map((n) => n.label));
    expect(titles).toEqual(["Spots"]);
    const rows = visibleRows(sections, openAll(sections));
    expect(rows.map((r) => r.node.label)).toEqual([
      "Spots",
      "Spot 1",
      "Spot 1 · Pan",
      "Spot 2",
      "Spot 2 · Pan",
    ]);
    expect(filterTree(buildTree(show()), "zzz")).toEqual([]);
    expect(filterTree(buildTree(show()), "Spot").length).toBeGreaterThan(0);
    expect(
      filterTree(buildTree(show()), "1.13").flatMap((s) => s.nodes.map((n) => n.label)),
    ).toEqual(["Spots"]);
    expect(filterTree(buildTree(show()), "gobo").length).toBe(1);
  });

  // @req NFR-048
  it("searches 4 universes of 512 patched channels within 300 ms", () => {
    const fixtures = Array.from({ length: 4 * 64 }, (_, i) => ({
      ...fixture(
        i + 1,
        `Fixture ${i + 1}`,
        ["Intensity", "Red", "Green", "Blue", "Pan", "Tilt", "Zoom", "Gobo"],
        1 + (i % 64) * 8,
      ),
      universe: 1 + Math.floor(i / 64),
    }));
    const big = show({
      fixtures,
      groups: [{ name: "Rows", fixtures: fixtures.slice(0, 100).map((f) => f.id) }],
    });
    const tree = buildTree(big);
    const t0 = performance.now();
    const rows = visibleRows(filterTree(tree, "zoom"), openAll(filterTree(tree, "zoom")));
    expect(performance.now() - t0).toBeLessThan(300);
    expect(rows.length).toBeGreaterThan(256);
  });

  // @req US-169, FR-426
  it("opens the groups and fixtures that hold the current targets", () => {
    const sections = buildTree(show());
    const open = expandedFor(sections, [{ type: "Channel", universe: 1, channel: 2 }]);
    const rows = visibleRows(sections, open).map((r) => r.node.label);
    expect(rows).toContain("Par 1 · Red");
    expect(rows).not.toContain("Spot 1 · Pan");
  });

  // @req US-170, FR-430
  it("opens and closes all branches", () => {
    const sections = buildTree(show());
    expect(visibleRows(sections, new Set()).map((r) => r.node.label)).toEqual(["Pars", "Spots"]);
    expect(visibleRows(sections, openAll(sections)).length).toBeGreaterThan(20);
  });
});

describe("ticking in the target picker", () => {
  // @req US-170, FR-429
  it("lists one type flat, with counts, and ticks all shown that are not included", () => {
    const s = show();
    expect(flatEntries(s, "Groups", "").map((e) => e.label)).toEqual(["Pars", "Spots"]);
    expect(flatEntries(s, "Fixtures", "spot").map((e) => e.label)).toEqual(["Spot 1", "Spot 2"]);
    const shown = flatEntries(s, "Fixtures", "");
    expect(tickAll([], shown, s)).toHaveLength(4);
    expect(tickAll([spots], shown, s).map(linkKey)).toEqual([
      "group:Spots",
      "fixture:1",
      "fixture:2",
    ]);
  });

  // @req US-170, FR-431
  it("summarises the ticked entries", () => {
    const s = show();
    expect(summaryOf([], s).text).toBe("Nothing ticked: the control will operate nothing");
    const sum = summaryOf([pars, par1, { type: "Channel", universe: 1, channel: 11 }], s);
    expect(sum).toMatchObject({ groups: 1, fixtures: 1, channels: 1, groupChannels: 0 });
    expect(sum.included).toBeGreaterThan(0);
    expect(sum.text).toContain("1 group");
  });

  // @req US-170, FR-432
  it("names the entry that includes a fixture or channel", () => {
    const s = show();
    const entries = (key: string) => {
      const sections = buildTree(s);
      const find = (nodes: ReturnType<typeof buildTree>[number]["nodes"]): never | unknown => {
        for (const n of nodes) {
          if (n.key === key) return n;
          const sub = find(n.children);
          if (sub) return sub;
        }
        return undefined;
      };
      return find(sections.flatMap((x) => x.nodes)) as ReturnType<
        typeof buildTree
      >[number]["nodes"][number];
    };
    expect(coveredBy(entries("fixture:1").link, [pars], s)).toBe("Pars");
    expect(coveredBy(entries("channel:1.2").link, [par1], s)).toBe("Par 1");
    expect(coveredBy(entries("channel:1.2").link, [pars], s)).toBe("Pars");
    expect(coveredBy(entries("fixture:3").link, [pars], s)).toBeUndefined();
    expect(coveredBy(pars, [pars], s)).toBeUndefined();
  });

  // @req US-170, FR-433
  it("applies only the ticked entries no other ticked entry includes", () => {
    const s = show();
    expect(
      applyTargets([par1, pars, spots, { type: "Channel", universe: 1, channel: 2 }], s),
    ).toEqual([pars, spots]);
    expect(applyTargets([], s)).toEqual([]);
  });

  // @req US-170, FR-433
  it("keeps the send amount of a target that stays and drops the others", () => {
    const c = setSend(
      setSend(
        { name: "C", kind: "Fader", x: 1, y: 1, w: 1, h: 1, targets: [pars, par1] },
        pars,
        40,
      ),
      par1,
      70,
    );
    const next = keepSendsFor(c, [pars]);
    expect(next.sends).toEqual([{ target: "group:Pars", amount: 40 }]);
  });
});

describe("the keyboard in the picker tree", () => {
  const sections = buildTree(show());
  const open = new Set<string>();
  const rows = () => visibleRows(sections, open);

  // @req NFR-049
  it("moves with the arrows, opens with right, closes with left and ticks with space", () => {
    const first = at(rows(), 0).path;
    const second = at(rows(), 1).path;
    expect(navigate(rows(), open, first, "ArrowDown")).toEqual({ focus: second });
    expect(navigate(rows(), open, first, "ArrowRight")).toEqual({ open: first });
    expect(navigate(rows(), new Set([first]), first, "ArrowLeft")).toEqual({ close: first });
    expect(navigate(rows(), open, first, " ")).toEqual({ tick: first });
    expect(navigate(rows(), open, first, "ArrowUp")).toEqual({ focus: first });
    expect(navigate(rows(), open, first, "End")).toEqual({
      focus: at(rows(), rows().length - 1).path,
    });
    expect(navigate(rows(), open, first, "Home")).toEqual({ focus: first });
  });

  // @req NFR-049
  it("moves into the first child with right on an open branch and to the parent with left", () => {
    const opened = new Set([at(rows(), 0).path]);
    const withKids = visibleRows(sections, opened);
    const first = at(withKids, 0).path;
    expect(navigate(withKids, opened, first, "ArrowRight")).toEqual({
      focus: at(withKids, 1).path,
    });
    expect(navigate(withKids, opened, at(withKids, 1).path, "ArrowLeft")).toEqual({ focus: first });
  });
});

describe("leaving the target picker", () => {
  // @req US-170, FR-434
  it("changes nothing on Cancel, the close button or Escape", () => {
    for (const how of ["Cancel", "Close", "Escape"] as const) {
      expect(exitPicker([pars, par1], how, show())).toEqual({
        picked: [pars, par1],
        done: true,
        targets: null,
      });
    }
  });

  // @req US-170, FR-434
  it("unticks everything on Untick all but changes the control only on Apply", () => {
    const unticked = exitPicker([pars, par1], "Untick all", show());
    expect(unticked).toEqual({ picked: [], done: false, targets: null });
    expect(exitPicker(unticked.picked, "Apply", show())).toEqual({
      picked: [],
      done: true,
      targets: [],
    });
  });

  // @req US-170, FR-433
  it("applies the ticked entries nothing else includes", () => {
    expect(exitPicker([pars, par1], "Apply", show()).targets).toEqual([pars]);
  });
});
