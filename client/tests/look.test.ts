// Contrast and sizes of the shared look (ADR-0042 as amended, ADR-0063).
import { describe, expect, it } from "vitest";
import css from "../src/app.css?raw";
import shell from "../src/App.svelte?raw";
import masters from "../src/Masters.svelte?raw";

const app = `${shell}\n${masters}`;

/** The value of a custom property in the first `:root` block of app.css. */
function token(name: string, source = css): string {
  const match = new RegExp(`--${name}:\\s*([^;]+);`).exec(source);
  if (!match) throw new Error(`token --${name} missing`);
  return (match[1] ?? "").trim();
}

/** The `:root` block inside the `(pointer: coarse)` media query. */
const coarse = /@media \(pointer: coarse\) \{\s*:root \{([^}]*)\}/.exec(css)?.[1] ?? "";

function luminance(hex: string): number {
  const channel = (i: number) => {
    const c = parseInt(hex.slice(1 + 2 * i, 3 + 2 * i), 16) / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * channel(0) + 0.7152 * channel(1) + 0.0722 * channel(2);
}

function contrast(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x) as [number, number];
  return (hi + 0.05) / (lo + 0.05);
}

const backgrounds = ["bg", "surface", "surface-2"];

describe("dark screens with high contrast", () => {
  // @req US-110, NFR-056
  it("shows light text on a dark background", () => {
    expect(luminance(token("text"))).toBeGreaterThan(luminance(token("bg")));
    expect(luminance(token("bg"))).toBeLessThan(0.02);
  });

  // @req US-110, NFR-056
  it("gives every text, value and state colour a contrast of at least 4.5:1", () => {
    for (const text of ["text", "muted", "label", "accent", "ok", "danger", "info"]) {
      for (const bg of backgrounds) {
        expect(contrast(token(text), token(bg)), `${text} on ${bg}`).toBeGreaterThanOrEqual(4.5);
      }
    }
    expect(contrast(token("accent-ink"), token("accent"))).toBeGreaterThanOrEqual(4.5);
    expect(contrast(token("accent"), token("accent-bg"))).toBeGreaterThanOrEqual(4.5);
    expect(contrast(token("ok"), token("ok-bg"))).toBeGreaterThanOrEqual(4.5);
    expect(contrast(token("danger"), token("danger-bg"))).toBeGreaterThanOrEqual(4.5);
  });

  // @req US-110, NFR-056
  it("gives control borders and focus marks a contrast of at least 3:1", () => {
    for (const border of ["control-line", "accent", "ok-line", "danger-line", "info-line"]) {
      for (const bg of backgrounds) {
        expect(contrast(token(border), token(bg)), `${border} on ${bg}`).toBeGreaterThanOrEqual(3);
      }
    }
    expect(css).toMatch(/button,\s*a\.button \{[^}]*border: 1px solid var\(--control-line\)/);
  });
});

describe("sizes of live controls and rows", () => {
  const px = (value: string) => Number(value.replace("px", ""));

  // @req US-110, NFR-057
  it("keeps masters, navigation and live controls at 44 pixels also with a mouse", () => {
    expect(px(token("live-h"))).toBeGreaterThanOrEqual(44);
    expect(coarse).not.toMatch(/--live-h/);
    expect(app).toMatch(/\.masters[^{]*\{[^}]*var\(--live-h\)/);
    expect(app).toMatch(/\.tabs button[^{]*\{[^}]*var\(--live-h\)/);
  });

  // @req FR-553, FR-1621, FR-026, FR-028
  it("builds the masters strip of Live like the board: tall grand master, big buttons, Tap and Speed", () => {
    expect(masters).toMatch(/\.gmbox \.vf \{[^}]*writing-mode: vertical-lr/);
    expect(masters).toMatch(/\.strip \.blackout \{\s*min-height: 64px/);
    expect(masters).toMatch(/\.strip \.freeze \{\s*min-height: 56px/);
    expect(masters).toMatch(/\.strip \.stopall \{\s*min-height: 64px/);
    expect(masters).toMatch(/\.strip \.tapbox \{\s*min-height: 72px/);
    expect(masters).toMatch(/width: 136px/);
    expect(masters).toContain("running`");
  });

  // @req US-110, NFR-057
  it("keeps rows of tables and lists at least 32 pixels high", () => {
    expect(px(token("row-h"))).toBeGreaterThanOrEqual(32);
    expect(px(token("row-h", coarse))).toBeGreaterThanOrEqual(32);
  });
});

describe("touch replaces the right mouse button", () => {
  // @req US-109, FR-514
  it("shows the ⋯ button only while the device is operated by touch", () => {
    expect(css).toMatch(/\.dots \{[^}]*display: none/);
    expect(coarse === "" ? "" : css).toMatch(
      /@media \(pointer: coarse\) \{[^@]*\.dots \{[^}]*display: inline-flex/,
    );
  });
});

describe("the look of UI prototype 2 (ADR-0090)", () => {
  const px = (value: string) => Number(value.replace("px", ""));

  // @req US-110, NFR-056
  it("bundles Inter and loads no font from the network", () => {
    expect(css).toMatch(
      /@font-face \{[^}]*font-family: Inter;[^}]*url\("\.\/fonts\/[^"]+\.woff2"\)/,
    );
    expect(css).not.toMatch(/https?:\/\//);
    expect(token("font")).toMatch(/^Inter,/);
    expect(token("mono")).toMatch(/ui-monospace/);
  });

  // @req US-110, NFR-056
  it("has the blue accent, the roomy sizes and the cards of the boards", () => {
    expect(token("accent").toLowerCase()).toBe("#4c9aff");
    expect(token("accent-bg").toLowerCase()).toBe("#1c2b44");
    expect(token("surface").toLowerCase()).toBe("#12151b");
    expect(px(token("fs"))).toBe(14);
    expect(px(token("row-h"))).toBeGreaterThanOrEqual(44);
    expect(px(token("top-h"))).toBe(60);
    expect(px(token("radius"))).toBe(8);
  });

  // @req US-110, NFR-057
  it("shows the active screen as a filled pill in the top bar", () => {
    expect(shell).toMatch(
      /\.nav button\[aria-current="page"\] \{[^}]*background: var\(--accent-bg\)/,
    );
  });
});
