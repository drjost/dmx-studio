// The formula language of the expression device (ADR-0062), the same
// grammar as server/src/expression.rs: a recursive-descent parser that
// compiles a text once to a tree, and an evaluator that runs the tree
// without a library, without eval and without new Function. Both sides run
// tests/data/expression-cases.json, so the live plot shows what the engine
// sends. Messages are plain operator words and equal on both sides.
//
// A formula of a Script step of an effect (ADR-0111) is compiled with the
// lanes of the step: they are variables, and pi, the comparisons and `if`
// join the language.

/** The longest formula in characters and the deepest bracket nesting (FR-494). */
export const MAX_LENGTH = 256;
export const MAX_DEPTH = 32;

/** The values a formula can read (FR-491). */
export interface Vars {
  t: number;
  beat: number;
  i: number;
  n: number;
  value: number;
}

type Node =
  | { k: "num"; v: number }
  | { k: "var"; v: keyof Vars }
  | { k: "lane"; at: number }
  | { k: "cmp"; op: string; a: Node; b: Node }
  | { k: "neg"; a: Node }
  | { k: "bin"; op: string; a: Node; b: Node }
  | { k: "call"; f: string; args: Node[] };

/** A compiled formula. */
export interface Formula {
  /**
   * The result for `vars`; may be NaN or infinite where there is no number.
   * `lanes` are the values of the lanes the formula was compiled for.
   */
  eval(vars: Vars, lanes?: readonly number[]): number;
  /** The result limited to 0 … 1, or null where the formula gives no number (FR-496). */
  level(vars: Vars): number | null;
}

export type Compiled = { ok: true; formula: Formula } | { ok: false; error: string };

const FUNCTIONS: Record<string, number> = {
  sin: 1,
  cos: 1,
  abs: 1,
  min: 2,
  max: 2,
  floor: 1,
  sqrt: 1,
  pow: 2,
  clamp: 3,
  noise: 1,
};
const VARIABLES = ["t", "beat", "i", "n", "value"] as const;

function smaller(a: number, b: number): number {
  return Number.isNaN(a) || Number.isNaN(b) ? NaN : a < b ? a : b;
}

function larger(a: number, b: number): number {
  return Number.isNaN(a) || Number.isNaN(b) ? NaN : a > b ? a : b;
}

function power(a: number, b: number): number {
  return Number.isFinite(a) && Number.isFinite(b) ? Math.pow(a, b) : NaN;
}

/** A step noise, from 0 up to but not including 1, hashed in 32-bit words
 * like the engine does. */
export function noise(x: number): number {
  if (!Number.isFinite(x)) return NaN;
  const k = Math.min(9007199254740992, Math.max(-9007199254740992, Math.floor(x)));
  const low = k >>> 0;
  const high = Math.floor(k / 4294967296) >>> 0;
  let h = (Math.imul(low, 0x9e3779b1) ^ Math.imul(high, 0x85ebca6b) ^ 0x27d4eb2f) >>> 0;
  h = (h ^ (h >>> 16)) >>> 0;
  h = Math.imul(h, 0x7feb352d) >>> 0;
  h = (h ^ (h >>> 15)) >>> 0;
  h = Math.imul(h, 0x846ca68b) >>> 0;
  h = (h ^ (h >>> 16)) >>> 0;
  return h / 4294967296;
}

function compare(op: string, a: number, b: number): boolean {
  switch (op) {
    case "<":
      return a < b;
    case ">":
      return a > b;
    case "<=":
      return a <= b;
    case ">=":
      return a >= b;
    case "==":
      return a === b;
    default:
      return a !== b;
  }
}

const NO_LANES: readonly number[] = [];

function run(node: Node, v: Vars, lanes: readonly number[] = NO_LANES): number {
  switch (node.k) {
    case "num":
      return node.v;
    case "var":
      return v[node.v];
    case "lane":
      return lanes[node.at] ?? NaN;
    case "cmp":
      return compare(node.op, run(node.a, v, lanes), run(node.b, v, lanes)) ? 1 : 0;
    case "neg":
      return -run(node.a, v, lanes);
    case "bin": {
      const a = run(node.a, v, lanes);
      const b = run(node.b, v, lanes);
      switch (node.op) {
        case "+":
          return a + b;
        case "-":
          return a - b;
        case "*":
          return a * b;
        case "/":
          return a / b;
        case "%":
          return a % b;
        default:
          return power(a, b);
      }
    }
    case "call": {
      const arg = (k: number) => {
        const a = node.args[k];
        return a ? run(a, v, lanes) : NaN;
      };
      switch (node.f) {
        case "sin":
          return Math.sin(arg(0));
        case "cos":
          return Math.cos(arg(0));
        case "abs":
          return Math.abs(arg(0));
        case "min":
          return smaller(arg(0), arg(1));
        case "max":
          return larger(arg(0), arg(1));
        case "floor":
          return Math.floor(arg(0));
        case "sqrt":
          return Math.sqrt(arg(0));
        case "pow":
          return power(arg(0), arg(1));
        // Only the chosen branch is computed.
        case "if":
          return arg(0) !== 0 ? arg(1) : arg(2);
        case "clamp":
          return smaller(larger(arg(0), arg(1)), arg(2));
        default:
          return noise(arg(0));
      }
    }
  }
}

class Refused extends Error {}

type Token =
  | { type: "num"; v: number }
  | { type: "word"; v: string }
  | { type: "sign"; v: string }
  | { type: "cmp"; v: string }
  | { type: "end" };

class Parser {
  token: Token = { type: "end" };
  private at = 0;
  private from = 0;
  private depth = 0;

  constructor(
    private readonly chars: string[],
    /** The lanes of a Script step; none for the expression device. */
    private readonly lanes?: readonly string[],
  ) {
    this.advance();
  }

  private advance(): void {
    const chars = this.chars;
    while (this.at < chars.length && " \t\n\r".includes(chars[this.at] ?? "")) this.at++;
    this.from = this.at;
    if (this.at >= chars.length) {
      this.token = { type: "end" };
      return;
    }
    const c = chars[this.at] ?? "";
    const digit = (d: string | undefined) => d !== undefined && d >= "0" && d <= "9";
    const letter = (d: string | undefined) =>
      d !== undefined && ((d >= "a" && d <= "z") || (d >= "A" && d <= "Z"));
    if (digit(c) || c === ".") {
      let end = this.at;
      let dot = false;
      let digits = 0;
      for (; end < chars.length; end++) {
        if (digit(chars[end])) digits++;
        else if (chars[end] === "." && !dot) dot = true;
        else break;
      }
      const text = chars.slice(this.at, end).join("");
      if (digits === 0) throw new Refused(`"${text}" is not a number.`);
      this.at = end;
      this.token = { type: "num", v: Number(text) };
    } else if (letter(c) || c === "_") {
      let end = this.at;
      while (end < chars.length && (letter(chars[end]) || digit(chars[end]) || chars[end] === "_"))
        end++;
      this.token = { type: "word", v: chars.slice(this.at, end).join("") };
      this.at = end;
    } else if (this.lanes && "<>=!".includes(c)) {
      const equals = chars[this.at + 1] === "=";
      if (!equals && c !== "<" && c !== ">")
        throw new Refused(`The sign "${c}" is not allowed here.`);
      this.token = { type: "cmp", v: equals ? `${c}=` : c };
      this.at += equals ? 2 : 1;
    } else if ("+-*/%^(),".includes(c)) {
      this.token = { type: "sign", v: c };
      this.at++;
    } else {
      throw new Refused(`The sign "${c}" is not allowed here.`);
    }
  }

  atEnd(): boolean {
    return this.token.type === "end";
  }

  unexpected(): Refused {
    if (this.token.type === "end") return new Refused("The formula ends too early.");
    return new Refused(`"${this.chars.slice(this.from, this.at).join("")}" is not expected here.`);
  }

  private sign(c: string): boolean {
    return this.token.type === "sign" && this.token.v === c;
  }

  /** Sums, compared from the left (ADR-0111). */
  expr(): Node {
    let left = this.sum();
    while (this.token.type === "cmp") {
      const op = this.token.v;
      this.advance();
      left = { k: "cmp", op, a: left, b: this.sum() };
    }
    return left;
  }

  private sum(): Node {
    let left = this.term();
    while (this.sign("+") || this.sign("-")) {
      const op = (this.token as { v: string }).v;
      this.advance();
      left = { k: "bin", op, a: left, b: this.term() };
    }
    return left;
  }

  private term(): Node {
    let left = this.unary();
    while (this.sign("*") || this.sign("/") || this.sign("%")) {
      const op = (this.token as { v: string }).v;
      this.advance();
      left = { k: "bin", op, a: left, b: this.unary() };
    }
    return left;
  }

  /** A leading sign binds more loosely than ^, so -2^2 is -4. */
  private unary(): Node {
    if (this.sign("-")) {
      this.advance();
      return { k: "neg", a: this.unary() };
    }
    if (this.sign("+")) {
      this.advance();
      return this.unary();
    }
    return this.power();
  }

  /** ^ groups from the right and takes a signed exponent. */
  private power(): Node {
    const base = this.primary();
    if (this.sign("^")) {
      this.advance();
      return { k: "bin", op: "^", a: base, b: this.unary() };
    }
    return base;
  }

  private open(): void {
    this.depth++;
    if (this.depth > MAX_DEPTH)
      throw new Refused(`The brackets are nested deeper than ${MAX_DEPTH} levels.`);
    this.advance();
  }

  private close(): void {
    if (this.sign(")")) {
      this.depth--;
      this.advance();
    } else if (this.token.type === "end") {
      throw new Refused("A closing bracket is missing.");
    } else {
      throw this.unexpected();
    }
  }

  private primary(): Node {
    const token = this.token;
    if (token.type === "num") {
      this.advance();
      return { k: "num", v: token.v };
    }
    if (token.type === "sign" && token.v === "(") {
      this.open();
      const inner = this.expr();
      this.close();
      return inner;
    }
    if (token.type === "word") {
      const word = token.v;
      const script = this.lanes !== undefined;
      const isFunction =
        Object.prototype.hasOwnProperty.call(FUNCTIONS, word) || (script && word === "if");
      const lane = this.lanes?.indexOf(word) ?? -1;
      let node: Node | undefined;
      if (isFunction) node = undefined;
      else if ((VARIABLES as readonly string[]).includes(word))
        node = { k: "var", v: word as keyof Vars };
      else if (lane >= 0) node = { k: "lane", at: lane };
      else if (script && word === "pi") node = { k: "num", v: Math.PI };
      else if (word === "PI") node = { k: "num", v: Math.PI };
      else if (word === "TAU") node = { k: "num", v: 2 * Math.PI };
      else throw new Refused(`"${word}" is not known here.`);
      // The word is known before the next sign is read, so that the first
      // problem from the left is the one named.
      this.advance();
      const call = this.sign("(");
      if (isFunction) {
        if (!call) throw new Refused(`"${word}" needs brackets with its values.`);
        return this.call(word, FUNCTIONS[word] ?? 3);
      }
      if (call) throw new Refused(`"${word}" is not a function.`);
      return node as Node;
    }
    throw this.unexpected();
  }

  private call(word: string, count: number): Node {
    this.open();
    const args: Node[] = [];
    for (;;) {
      args.push(this.expr());
      if (this.sign(",")) this.advance();
      else break;
    }
    this.close();
    if (args.length !== count)
      throw new Refused(`"${word}" needs ${count} ${count === 1 ? "value" : "values"}.`);
    return { k: "call", f: word, args };
  }
}

/**
 * Compiles `text` once; the result is evaluated per point of a plot (FR-494).
 * With `lanes` it is the formula of a Script step, which reads them by name.
 */
// @req FR-833
export function compile(text: string, lanes?: readonly string[]): Compiled {
  const chars = Array.from(text);
  if (chars.length > MAX_LENGTH)
    return { ok: false, error: `The formula is longer than ${MAX_LENGTH} characters.` };
  try {
    const parser = new Parser(chars, lanes);
    if (parser.token.type === "end") return { ok: false, error: "The formula is empty." };
    const root = parser.expr();
    if (!parser.atEnd()) throw parser.unexpected();
    const formula: Formula = {
      eval: (vars, values) => run(root, vars, values),
      level: (vars) => {
        const result = run(root, vars);
        return Number.isFinite(result) ? Math.min(1, Math.max(0, result)) : null;
      },
    };
    return { ok: true, formula };
  } catch (error) {
    if (error instanceof Refused) return { ok: false, error: error.message };
    return { ok: false, error: "The formula cannot be read." };
  }
}

/** The message under the formula field, or an empty string for a valid
 * text (FR-494). */
export function formulaError(text: string): string {
  const result = compile(text);
  return result.ok ? "" : result.error;
}

/** The default variables of the shared test table. */
export const START: Vars = { t: 0, beat: 0, i: 0, n: 1, value: 0 };
