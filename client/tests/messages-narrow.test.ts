// The very narrow message bar (ADR-0187): how the bar is divided, the compact
// form of the phone and the measuring of the parts.
import { flushSync, mount, unmount } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import MessageBar from "../src/components/MessageBar.svelte";
import { divideBar, messages, states } from "../src/lib/messages.svelte";
import type { State } from "../src/protocol/State";
import { show } from "./fixtures/show";
import { button, click, must, text } from "./fixtures/dom";

let mounted: ReturnType<typeof mount> | undefined;

/** Widths of the parts as a browser measures them. */
const PHONE = { history: 60, compact: 32, action: 109, more: 30, gap: 4, padding: 8, least: 22 };
const WIDE = { history: 60, compact: 32, action: 117, more: 34, gap: 6, padding: 16, least: 36 };

type Sized = { id: string; width: number; emergency: boolean };
const emergency = (...widths: number[]): Sized[] =>
  widths.map((width, i) => ({ id: `e${i}`, width, emergency: true }));
const ordinary = (...widths: number[]): Sized[] =>
  widths.map((width, i) => ({ id: `o${i}`, width, emergency: false }));

const SETS: Record<string, Sized[]> = {
  "no sign": [],
  "six ordinary": ordinary(28, 28, 28, 28, 28, 28),
  "a percentage": ordinary(59, 28),
  "one ordinary": ordinary(28),
  Blackout: emergency(78),
  "Blackout and two ordinary": [...emergency(78), ...ordinary(28, 59)],
  "connection, Blackout, Output off": emergency(106, 78, 83),
  "countdown, Blackout, Output off": emergency(113, 78, 83),
  "connection, Blackout, Output off and six ordinary": [
    ...emergency(106, 78, 83),
    ...ordinary(28, 28, 28, 28, 28, 59),
  ],
  "countdown, Blackout, Output off and six ordinary": [
    ...emergency(113, 78, 83),
    ...ordinary(28, 28, 28, 28, 28, 28),
  ],
};
const ROWS = (
  [
    ["phone", [320, 360, 390, 640, 844]],
    ["wide", [600, 1024, 1440]],
  ] as const
).flatMap(([layout, widths]) =>
  widths.flatMap((width) =>
    Object.keys(SETS).flatMap((set) =>
      [false, true].flatMap((idle) =>
        // Without a message there is no action.
        (idle ? [false] : [false, true]).map(
          (withAction) => [layout, width, set, idle, withAction] as const,
        ),
      ),
    ),
  ),
);

describe("dividing the bar", () => {
  // @req US-899, US-901, FR-1613, FR-1617, FR-1619
  it.each(ROWS)(
    "divides a %s bar of %i px with %s (idle %s, action %s)",
    (layout, width, set, idle, withAction) => {
      const phone = layout === "phone";
      const space = phone ? PHONE : WIDE;
      const signs = SETS[set] ?? [];
      const action = withAction ? space.action : 0;
      const result = divideBar({ width, history: space.history, action, signs, phone, idle });
      const { shown, more, message } = result;
      const compact = (result as { compact?: boolean }).compact;
      const folded = signs.filter((s) => !s.emergency).length;
      const ordinaryShown = shown.filter((s) => !s.emergency).length;
      const part = idle ? 0 : phone ? Math.max(140, width * 0.45) : Math.min(260, width * 0.35);

      // Emergency signs are never folded; the ordinary ones keep their order.
      expect(shown).toEqual(signs.slice(0, shown.length));
      expect(ordinaryShown).toBe(shown.length - signs.filter((s) => s.emergency).length);
      expect(shown.length + more).toBe(signs.length);
      expect(typeof compact).toBe("boolean");
      // "+N" never stands for one sign that is no wider than itself.
      if (!compact && more === 1) expect(signs.at(-1)?.width).toBeGreaterThan(space.more);
      if (!phone) expect(compact).toBe(false);
      if (!withAction) expect(result.action).toBe(false);

      // Ordinary signs give way before the action, the action before compact.
      if (withAction && !result.action) expect(ordinaryShown).toBe(0);
      if (compact) {
        expect(result.action).toBe(false);
        expect(ordinaryShown).toBe(0);
        // Compact only where the usual form is too narrow for the message.
        const urgent = signs.filter((s) => s.emergency);
        const items = urgent.length + (folded > 0 ? 1 : 0);
        const usual =
          width -
          space.padding -
          space.history -
          urgent.reduce((sum, s) => sum + s.width, 0) -
          (folded > 0 ? space.more : 0) -
          (items + 1) * space.gap;
        expect(usual).toBeLessThan(part);
      }
      if (result.action) expect(message).toBeGreaterThanOrEqual(part);
      if (phone && !compact && width >= 360) expect(message).toBeGreaterThanOrEqual(part);

      // All parts with their gaps; the message is one of them, "+N" and "History"
      // are one in the compact form.
      const parts = [
        ...shown.map((s) => s.width - (compact ? 6 : 0)),
        ...(more > 0 && !compact ? [space.more] : []),
        compact ? space.compact : space.history,
      ];
      const used = (button: number) => {
        const all = button > 0 ? [...parts, button] : parts;
        return space.padding + all.reduce((sum, w) => sum + w, 0) + all.length * space.gap;
      };
      const shortest = result.action ? Math.min(action, space.least) : 0;
      const whole = result.action ? action : 0;
      if (width >= 360) expect(used(shortest) + message).toBeLessThanOrEqual(width);
      // Nothing of the bar is thrown away.
      expect(message).toBeGreaterThanOrEqual(width - used(whole));
    },
  );

  // @req US-901, FR-1617, FR-1619
  it.each([106, 113])(
    "leaves the message at least 40 px of 360 beside an emergency sign of %i px",
    (first) => {
      const signs = [...emergency(first, 78, 83), ...ordinary(28, 28, 28, 28, 28, 28)];
      const result = divideBar({ width: 360, history: 60, action: 109, signs, phone: true });
      expect(result).toMatchObject({ compact: true, action: false, more: 6 });
      expect(result.message).toBeGreaterThanOrEqual(40);
      expect(result.message).toBeLessThanOrEqual(360 - 8 - 32 - (first + 161 - 18) - 4 * 4);
    },
  );

  // The case seen: "Output off" as the message and one universe without a node.
  // @req US-899, US-901, FR-1617
  it.each([28, 30])("shows a single ordinary sign of %i px in place of +1", (only) => {
    const signs = ordinary(only);
    const result = divideBar({ width: 390, history: 60, action: 109, signs, phone: true });
    // The message keeps its 45 %, the action is shortened.
    expect(result).toMatchObject({ more: 0, action: true, compact: false, message: 0.45 * 390 });
    expect(result.shown).toEqual(signs);
  });

  // @req US-899, FR-1617
  it("shows a single ordinary sign of 28 px in place of +1 on the wide layout", () => {
    const signs = [...emergency(113, 87, 110), ...ordinary(28)];
    const result = divideBar({ width: 600, history: 60, action: 0, signs, phone: false });
    expect(result).toMatchObject({ more: 0, message: 600 - 16 - 60 - 338 - 5 * 6 });
    expect(result.shown).toEqual(signs);
  });

  // @req US-899, FR-1617
  it("folds a single ordinary sign that is wider than +N", () => {
    const signs = ordinary(59);
    const result = divideBar({ width: 390, history: 60, action: 109, signs, phone: true });
    expect(result).toMatchObject({ more: 1, compact: false });
  });

  // @req US-899, FR-1617
  it("counts 30 px for +N on the phone", () => {
    const signs = ordinary(28, 28, 28, 28);
    const result = divideBar({ width: 360, history: 60, action: 0, signs, phone: true });
    // 360 - 8 - 60, two signs, +N and four gaps.
    expect(result).toMatchObject({ more: 2, message: 190 });
  });

  // @req US-899, FR-1617
  it("counts 34 px for +N on the wide layout", () => {
    const signs = ordinary(28, 28, 28, 28, 28, 28, 28, 28, 28, 28);
    const result = divideBar({ width: 600, history: 60, action: 0, signs, phone: false });
    // 600 - 16 - 60, seven signs, +N and nine gaps.
    expect(result).toMatchObject({ more: 3, message: 240 });
  });
});

type Measure = { widths: number[]; width: number; history?: number; action?: number };

function render(layout: "wide" | "phone", measure?: Measure) {
  // `measure` as it is to be: the width of the bar in place of the room for signs.
  const props = { layout, measure: measure as never };
  mounted = mount(MessageBar, { target: document.body, props });
  flushSync();
  return must(document.querySelector('[role="region"][aria-label="Messages"]'));
}

const rig = (patch: Partial<State>) => show({ fixtures: [], universes: [], ...patch });
const emergencies = () =>
  states(rig({ blackout: true, output_enabled: false, fallback_active: true }), "outdated");
const all = () =>
  states(
    rig({
      blackout: true,
      output_enabled: false,
      fallback_active: true,
      frozen: true,
      grand_master: 60,
      preparing_nodes: true,
    }),
    "outdated",
  );
/** Signs beside the message "Connection lost": Fallback look, Blackout, Output off. */
const narrow = { widths: [106, 78, 83, 59, 28, 28], width: 360, history: 60, action: 109 };

const toggle = (bar: Element) =>
  must(bar.querySelector<HTMLButtonElement>("button[aria-expanded]"));
const dialog = () => document.querySelector('[role="dialog"][aria-label="History"]');
const signs = (bar: Element) => [
  ...bar.querySelectorAll<HTMLButtonElement>(":scope > button.sign"),
];

beforeEach(() => {
  vi.useFakeTimers();
  sessionStorage.clear();
  messages.reset();
});

afterEach(async () => {
  if (mounted) await unmount(mounted);
  mounted = undefined;
  document.body.innerHTML = "";
  messages.reset();
  vi.useRealTimers();
});

const FOUR = [113, 78, 83, 106];
const FIVE = [106, 113, 78, 83, 106];
const MANY = [360, 390].flatMap((width) =>
  [FOUR, FIVE].flatMap((natural) =>
    [false, true].flatMap((idle) =>
      [false, true].map((behind) => [width, natural.length, natural, idle, behind] as const),
    ),
  ),
);

/** What `divideBar` says of each sign it shows: its width in the bar, its padding off. */
const widthsOf = (result: object) => (result as { widths?: number[] }).widths ?? [];

describe("four and more emergency signs", () => {
  // @req US-899, US-901, FR-1617, FR-1619
  it.each(MANY)(
    "shortens them on %i px: %i emergency signs %s (idle %s, ordinary behind %s)",
    (width, _, natural, idle, behind) => {
      const signs = [...emergency(...natural), ...(behind ? ordinary(28, 59) : [])];
      const action = idle ? 0 : 109;
      const result = divideBar({ width, history: 60, action, signs, phone: true, idle });
      const widths = widthsOf(result);
      expect(result).toMatchObject({ compact: true, action: false, more: behind ? 2 : 0 });
      expect(result.shown).toHaveLength(natural.length);
      expect(widths).toHaveLength(natural.length);
      widths.forEach((w, i) => {
        expect(w).toBeGreaterThanOrEqual(28);
        expect(w).toBeLessThanOrEqual(must(natural[i]) - 6);
        // A sign that is wider by nature does not end up narrower than another.
        natural.forEach((other, j) => {
          if (must(natural[i]) >= other) expect(w).toBeGreaterThanOrEqual(must(widths[j]) - 1);
        });
      });
      // The message (also an empty one), the signs, the one button and the gaps.
      const signsAndGaps = widths.reduce((sum, w) => sum + w, 0) + (natural.length + 1) * 4;
      const used = 8 + signsAndGaps + 32 + result.message;
      expect(used).toBeLessThanOrEqual(width);
      if (!idle) expect(result.message).toBeGreaterThanOrEqual(40);
      // Shortened no more than needed.
      const whole = natural.reduce((sum, w) => sum + w - 6, 0);
      const free = width - 8 - 32 - (natural.length + 1) * 4 - (idle ? 0 : 40);
      expect(signsAndGaps - (natural.length + 1) * 4).toBeGreaterThanOrEqual(
        Math.min(whole, free - natural.length),
      );
    },
  );

  // @req US-901, FR-1617
  it.each([106, 113])("leaves three signs whole at 360 px, the first of %i px", (first) => {
    const signs = emergency(first, 78, 83);
    const result = divideBar({ width: 360, history: 60, action: 109, signs, phone: true });
    expect(widthsOf(result)).toEqual([first - 6, 72, 77]);
  });

  // @req US-901, FR-1617
  it("leaves four signs whole where they fit", () => {
    const signs = emergency(...FOUR);
    const result = divideBar({ width: 640, history: 60, action: 0, signs, phone: true });
    expect(widthsOf(result)).toHaveLength(4);
    widthsOf(result).forEach((w, i) => expect(w).toBeGreaterThanOrEqual(must(FOUR[i]) - 6));
  });
});

describe("compact message bar", () => {
  // @req US-911, US-899, US-901, FR-1617, FR-1618, FR-1636
  it("keeps all critical phone signs and puts ordinary states in History", () => {
    messages.setStates(all());
    const bar = render("phone", narrow);
    expect(bar.querySelectorAll("button[aria-expanded]")).toHaveLength(1);
    const one = toggle(bar);
    expect(one.getAttribute("aria-label")).toBe("History");
    expect(one.getAttribute("title")).toBe("History");
    expect([...bar.querySelectorAll('button[aria-label^="+"]')]).toEqual([]);
    expect(signs(bar).map((s) => s.getAttribute("aria-label"))).toEqual([
      "Fallback look",
      "Blackout",
      "Output off",
      "Freeze",
    ]);
    expect(one.getAttribute("aria-expanded")).toBe("false");
    click("History", bar);
    expect(dialog()).not.toBeNull();
    for (const state of all()) expect(text(dialog())).toContain(state.text);
    expect(one.getAttribute("aria-expanded")).toBe("true");
    click("History", bar);
    expect(dialog()).toBeNull();
    expect(one.getAttribute("aria-expanded")).toBe("false");
  });

  // @req US-901, FR-1617, FR-1618
  it("shows the list symbol where no state stands behind it", () => {
    messages.setStates(emergencies());
    const bar = render("phone", narrow);
    const one = toggle(bar);
    expect(one.getAttribute("aria-label")).toBe("History");
    expect(one.getAttribute("title")).toBe("History");
    expect(text(one)).toBe("\u2630\uFE0E");
  });

  // @req US-901, FR-1617, FR-1619
  it("is 32 px wide, moves the signs closer and keeps their names whole", () => {
    messages.setStates(emergencies());
    const bar = render("phone", narrow);
    expect(getComputedStyle(toggle(bar)).width).toBe("32px");
    expect(signs(bar)).toHaveLength(3);
    for (const sign of signs(bar)) {
      expect(getComputedStyle(sign).paddingLeft).toBe("3px");
      expect(getComputedStyle(sign).paddingRight).toBe("3px");
      expect(text(sign)).toContain(must(sign.getAttribute("aria-label")));
    }
    // The action of the lost connection's neighbours has no place either.
    expect(bar.querySelector(".action")).toBeNull();
  });

  // @req US-901, FR-1619
  it("keeps History and full-size critical signs where the phone is wide enough", () => {
    messages.setStates(all());
    const bar = render("phone", { ...narrow, width: 844 });
    expect(text(toggle(bar))).toBe("History");
    for (const sign of signs(bar).filter((s) => s.getAttribute("aria-label") === "Blackout")) {
      expect(getComputedStyle(sign).paddingLeft).toBe("6px");
    }
    expect(button("Blackout", bar)).toBeDefined();
  });

  // @req US-901, FR-1617, FR-1619
  it("gives the measured width to the same division as the browser does", () => {
    messages.setStates(all());
    const bar = render("phone", { widths: [1], width: 1200 });
    expect(signs(bar)).toHaveLength(4);
    expect(text(toggle(bar))).toBe("History");
  });

  // @req US-901, FR-1617, FR-1619
  it("breaks the text of the message anywhere, only in the compact form", () => {
    messages.setStates(emergencies());
    const bar = render("phone", narrow);
    const wrap = (within: Element) =>
      getComputedStyle(must(within.querySelector("button.message .text"))).overflowWrap;
    expect(wrap(bar)).toBe("anywhere");
    void unmount(must(mounted));
    document.body.innerHTML = "";
    expect(wrap(render("phone", { ...narrow, width: 844 }))).not.toBe("anywhere");
  });

  // @req US-911, FR-1617, FR-1618, FR-1636
  it.each([1, 2])("keeps %i ordinary states in History without folding critical signs", (count) => {
    const ordinary = ["preparing", "grandmaster"].slice(0, count);
    messages.setStates(
      ["connection", "blackout", "output", "freeze", ...ordinary].map((id, i) => ({
        id,
        kind: "state" as const,
        text: id,
        sign: id,
        emergency: i < 3,
        at: Date.now(),
      })),
    );
    const bar = render("phone", narrow);
    expect(toggle(bar).getAttribute("aria-label")).toBe("History");
    expect(signs(bar).map((s) => s.getAttribute("aria-label"))).toEqual([
      "blackout",
      "output",
      "freeze",
    ]);
    click("History", bar);
    for (const name of ordinary) expect(text(dialog())).toContain(name);
  });

  // @req US-899, FR-1617
  it.each([
    [1, "+1 more state"],
    [2, "+2 more states"],
  ])("names +N with %i state behind it '%s'", (count, name) => {
    const ids = ["grandmaster", "preparing"].slice(0, count);
    messages.setStates(
      ids.map((id) => ({
        id,
        kind: "state" as const,
        text: id,
        sign: id,
        emergency: false,
        at: Date.now(),
      })),
    );
    messages.hint("Next");
    const bar = render("wide", { widths: [90, 90], width: 250, history: 60 });
    expect(button(name, bar).textContent?.trim()).toBe(`+${count}`);
  });

  // @req US-901, FR-1617
  it("draws four signs at their shortened widths, the name cut off and the symbol whole", () => {
    messages.setStates(
      states(rig({ blackout: true, output_enabled: false, fallback_active: true }), "outdated", 9),
    );
    const natural = [113, 106, 78, 83];
    const bar = render("phone", { widths: natural, width: 360, history: 60 });
    const list = messages.signs;
    expect(signs(bar)).toHaveLength(4);
    const expected = widthsOf(
      divideBar({
        width: 360,
        history: 60,
        action: 0,
        signs: emergency(...natural),
        phone: true,
      }),
    );
    expect(expected).toHaveLength(4);
    signs(bar).forEach((sign, i) => {
      const state = must(list[i]);
      expect(getComputedStyle(sign).width).toBe(`${expected[i]}px`);
      expect(sign.getAttribute("aria-label")).toBe(state.sign);
      expect(sign.getAttribute("title")).toBe(state.text);
      const name = must(sign.querySelector(".text"));
      expect(text(name)).toBe(state.sign);
      const style = getComputedStyle(name);
      expect([style.overflow, style.textOverflow, style.whiteSpace]).toEqual([
        "hidden",
        "ellipsis",
        "nowrap",
      ]);
      expect(name.querySelector(".symbol")).toBeNull();
      expect(getComputedStyle(must(sign.querySelector(".symbol"))).flexShrink).toBe("0");
    });
  });

  // @req US-899, FR-1616
  it("puts the focus on the one button when the message or a sign is pressed by key", () => {
    messages.setStates(all());
    while (messages.current) messages.press();
    messages.error("Refused");
    const bar = render("phone", narrow);
    const message = must(bar.querySelector<HTMLButtonElement>("button.message"));
    message.focus();
    message.click();
    flushSync();
    expect(document.activeElement).toBe(toggle(bar));
    const sign = button("Blackout", bar);
    sign.focus();
    sign.click();
    flushSync();
    expect(document.activeElement).toBe(toggle(bar));
  });

  // @req US-900, FR-1618
  it("returns the focus to the one button when Escape closes the history", () => {
    messages.setStates(all());
    const bar = render("phone", narrow);
    toggle(bar).focus();
    toggle(bar).click();
    flushSync();
    expect(dialog()).not.toBeNull();
    (document.activeElement ?? document.body).dispatchEvent(
      new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }),
    );
    flushSync();
    expect(dialog()).toBeNull();
    expect(document.activeElement).toBe(toggle(bar));
  });
});

// jsdom lays nothing out: these tests stand in for the observer and the widths,
// and read the cascade of the component's own style. They do not show that a
// browser measures the widths they assume.
describe("measuring the parts", () => {
  const widths: [string, number][] = [
    ["Fallback look", 106],
    ["Blackout", 78],
    ["Output off", 83],
    ["Settings", 109],
    ["History", 60],
  ];

  /** Every observer that still watches; `resized` calls them as a browser does. */
  const watching = new Set<() => void>();
  const resized = () => {
    [...watching].forEach((read) => read());
    flushSync();
  };
  /** The widths of the ordinary signs, so that a test can change them. */
  let ordinaryWidth = 28;

  beforeEach(() => {
    watching.clear();
    ordinaryWidth = 28;
    vi.stubGlobal(
      "ResizeObserver",
      class {
        constructor(private read: () => void) {}
        observe() {
          watching.add(this.read);
          this.read();
        }
        disconnect() {
          watching.delete(this.read);
        }
      },
    );
    Object.defineProperty(HTMLElement.prototype, "clientWidth", {
      configurable: true,
      get: () => 360,
    });
    Object.defineProperty(HTMLElement.prototype, "offsetWidth", {
      configurable: true,
      get(this: HTMLElement) {
        return widths.find(([name]) => text(this).includes(name))?.[1] ?? ordinaryWidth;
      },
    });
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    delete (HTMLElement.prototype as { clientWidth?: number }).clientWidth;
    delete (HTMLElement.prototype as { offsetWidth?: number }).offsetWidth;
  });

  // @req US-899, US-901, FR-1613, FR-1617, FR-1619
  it.each(["phone", "wide"] as const)(
    "measures the signs and the action of the %s bar unshrunk and with their padding inside",
    (layout) => {
      messages.setStates(all());
      messages.error("Universe 3 has no node", { label: "Settings › Output", run: () => {} });
      const bar = render(layout);
      const measured = [...bar.querySelectorAll(".sizes > span")];
      // Five active critical signs on the phone, plus History and the action.
      expect(measured).toHaveLength((layout === "phone" ? 5 : messages.signs.length) + 2);
      for (const part of measured) {
        const style = getComputedStyle(part);
        expect([part.className, style.flexShrink, style.boxSizing]).toEqual([
          part.className,
          "0",
          "border-box",
        ]);
      }
    },
  );

  // @req US-899, FR-1613, FR-1617
  it("measures the parts again when their size changes later, as with a late font", () => {
    Object.defineProperty(HTMLElement.prototype, "clientWidth", {
      configurable: true,
      get: () => 600,
    });
    messages.setStates(states(rig({ frozen: true, grand_master: 60, preparing_nodes: true })));
    messages.hint("Next");
    const bar = render("wide");
    const folded = () => bar.querySelectorAll('button[aria-label^="+"]').length;
    expect(signs(bar)).toHaveLength(3);
    expect(folded()).toBe(0);
    ordinaryWidth = 150;
    resized();
    expect(folded()).toBe(1);
    ordinaryWidth = 28;
    resized();
    expect(folded()).toBe(0);
    expect(signs(bar)).toHaveLength(3);
  });

  // @req US-901, FR-1617, FR-1619
  it("is compact on a measured phone bar of 360 px and still measures the usual signs", () => {
    messages.setStates(emergencies());
    const bar = render("phone");
    expect(toggle(bar).getAttribute("aria-label")).toBe("History");
    expect(text(toggle(bar))).toBe("\u2630\uFE0E");
    for (const part of bar.querySelectorAll(".sizes > span.sign")) {
      expect(getComputedStyle(part).paddingLeft).toBe("6px");
    }
  });
});
