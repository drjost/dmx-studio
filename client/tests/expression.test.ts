// The formula language in the client (ADR-0062): the same shared table of
// formulas as the engine's tests, so that the live plot gives the values
// the engine sends.
import { describe, expect, it } from "vitest";
import raw from "../../tests/data/expression-cases.json?raw";
import {
  MAX_DEPTH,
  MAX_LENGTH,
  START,
  compile,
  formulaError,
  type Vars,
} from "../src/lib/expression";

const table = JSON.parse(raw) as {
  valid: { formula: string; vars: Partial<Vars>; expected: number | null }[];
  invalid: { formula: string; error: string }[];
};

const close = (a: number, b: number) => Math.abs(a - b) <= 1e-9 * Math.max(1, Math.abs(b));

describe("the shared table of formulas", () => {
  // @req FR-491, FR-492, FR-493, FR-496
  it("gives every valid formula its value", () => {
    expect(table.valid.length).toBeGreaterThan(100);
    for (const c of table.valid) {
      const result = compile(c.formula);
      if (!result.ok) throw new Error(`${JSON.stringify(c.formula)} was refused: ${result.error}`);
      const got = result.formula.eval({ ...START, ...c.vars });
      if (c.expected === null) expect(Number.isFinite(got), c.formula).toBe(false);
      else expect(close(got, c.expected), `${c.formula} gave ${got}, not ${c.expected}`).toBe(true);
    }
  });

  // @req FR-494
  it("gives every invalid formula its message", () => {
    expect(table.invalid.length).toBeGreaterThan(40);
    for (const c of table.invalid) {
      const result = compile(c.formula);
      expect(result.ok, c.formula).toBe(false);
      if (!result.ok) expect(result.error, c.formula).toBe(c.error);
    }
  });
});

describe("the language", () => {
  const at = (text: string, vars: Partial<Vars> = {}) => {
    const result = compile(text);
    if (!result.ok) throw new Error(result.error);
    return result.formula.eval({ ...START, ...vars });
  };

  // @req FR-493
  it("binds ^ tighter than a sign and groups it from the right", () => {
    expect(at("-2^2")).toBe(-4);
    expect(at("2^3^2")).toBe(512);
    expect(at("-2*3")).toBe(-6);
    expect(at("1+2*3")).toBe(7);
  });

  // @req FR-494
  it("limits the text to 256 characters and 32 bracket levels", () => {
    expect(compile("0".repeat(MAX_LENGTH)).ok).toBe(true);
    expect(compile("0".repeat(MAX_LENGTH + 1)).ok).toBe(false);
    const nested = (n: number) => "(".repeat(n) + "1" + ")".repeat(n);
    expect(compile(nested(MAX_DEPTH)).ok).toBe(true);
    expect(compile(nested(MAX_DEPTH + 1)).ok).toBe(false);
    expect(formulaError("0.5 + 0.5*sin(beat)")).toBe("");
    expect(formulaError("0.5 + foo")).toBe('"foo" is not known here.');
  });

  // @req FR-496
  it("gives no level where the formula gives no number and limits the rest", () => {
    const level = (text: string) => {
      const r = compile(text);
      return r.ok ? r.formula.level(START) : undefined;
    };
    expect(level("1/0")).toBeNull();
    expect(level("sqrt(-1)")).toBeNull();
    expect(level("2")).toBe(1);
    expect(level("-3")).toBe(0);
    expect(level("0.25")).toBe(0.25);
  });

  // @req FR-494, FR-499, NFR-054
  it("never throws on hostile text", () => {
    const alphabet = "0123456789.+-*/%^(),  tbeatinvlsPUAOcosqrfmxpwdyz#é\n";
    let seed = 123456789;
    const next = () => {
      seed = (Math.imul(seed, 1103515245) + 12345) >>> 0;
      return seed;
    };
    const started = Date.now();
    let compiled = 0;
    for (let k = 0; k < 20000; k++) {
      const length = next() % 300;
      let text = "";
      for (let j = 0; j < length; j++) text += alphabet[next() % alphabet.length];
      const result = compile(text);
      if (result.ok) {
        compiled++;
        result.formula.level({ t: 1e300, beat: NaN, i: -1, n: 0, value: Infinity });
      }
    }
    const pieces = [
      "sin(t)",
      "noise(t*4)",
      "pow(i,n)",
      "t%0",
      "1/0",
      "sqrt(-1)",
      "clamp(t,1,0)",
      "2^t",
      "-t^2",
    ];
    for (let k = 0; k < 5000; k++) {
      let text = "";
      for (let j = next() % 8; j >= 0; j--) {
        if (text) text += "+-*/%^"[next() % 6];
        text += pieces[next() % pieces.length];
      }
      const result = compile(text);
      if (result.ok) {
        compiled++;
        for (const x of [0, 1e300, -1e300, NaN, Infinity])
          result.formula.level({ t: x, beat: x, i: x, n: x, value: x });
      }
    }
    expect(compiled).toBeGreaterThan(1000);
    expect(Date.now() - started).toBeLessThan(20000);
  });

  // @req NFR-055
  it("evaluates one second of a 4-universe show well within a second", () => {
    const result = compile("0.5 + 0.5*sin(beat/4*TAU + i/n*TAU) * noise(t*4)");
    if (!result.ok) throw new Error(result.error);
    const started = Date.now();
    let sum = 0;
    for (let frame = 0; frame < 40; frame++)
      for (let channel = 0; channel < 2048; channel++)
        sum +=
          result.formula.level({
            t: frame / 40,
            beat: frame / 20,
            i: channel,
            n: 2048,
            value: 0.5,
          }) ?? 0;
    expect(sum).toBeGreaterThan(0);
    expect(Date.now() - started).toBeLessThan(500);
  });
});
