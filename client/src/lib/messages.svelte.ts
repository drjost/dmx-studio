// The messages of the one message bar (ADR-0187): hints, confirmations and
// errors of this device, the states that still hold, and the history of the
// browser tab. Views hand their messages to `messages` and draw none.
import { untrack } from "svelte";
import type { ClientMessage } from "../protocol/ClientMessage";
import type { NodeList } from "../protocol/NodeList";
import type { State } from "../protocol/State";
import type { Status } from "./connection";
import { FLASH_WARNING } from "./effects";
import { percentText } from "./format";
import { countdownLine } from "./master";
import { universesWithoutOutput } from "./setup";
import { OUTPUT_TARGET, notices, type Notice, type View } from "./shell";

/** How long a confirmation is shown. */
export const CONFIRM_MS = 4000;
/** How many messages the history of a tab keeps. */
export const HISTORY_MAX = 100;
const STORAGE_KEY = "dmx-messages";
/** A repeated message writes the storage at most once in this time. */
const REPEAT_WRITE_MS = 1000;

export interface Action {
  label: string;
  run: () => void;
}

export interface Message {
  kind: "hint" | "confirm" | "error" | "state";
  /** The state it tells of, for the symbol of an ended one. */
  id?: string;
  text: string;
  action?: Action;
  /** When it came, or when its state began. */
  at: number;
}

export interface StateMessage extends Message {
  kind: "state";
  id: string;
  emergency: boolean;
  /** The short text of its sign. */
  sign: string;
  /** The percentage its sign shows beside the symbol (FR-1616). */
  percent?: string;
  /** What the state names; a new name shows its message again (FR-1616). */
  names?: string[];
}

interface Queued {
  message: Message;
  /** The latest raised is shown. */
  order: number;
}

interface Held {
  state: StateMessage;
  order: number;
  /** Its message is shown or waits; otherwise it is only a sign. */
  up: boolean;
}

// @req FR-1618
function stored(): Message[] {
  try {
    const list: unknown = JSON.parse(window.sessionStorage.getItem(STORAGE_KEY) ?? "[]");
    if (!Array.isArray(list)) return [];
    return (list as Message[]).filter(
      (m) => typeof m?.text === "string" && typeof m.at === "number",
    );
  } catch {
    return [];
  }
}

class Messages {
  /** Every message of the history, newest first; ended states among them. */
  #log: Message[] = $state.raw(stored());
  /** Hints, confirmations and errors that are still to be shown. */
  #queue: Queued[] = $state.raw([]);
  #states: Held[] = $state.raw([]);
  #open = $state(false);
  // @req FR-1636: track arrivals even when two share a timestamp.
  #unread = $state(false);
  get unread() {
    return this.#unread;
  }

  #order = 0;
  #written = 0;
  /** A repeat that is not in the storage yet. */
  #unwritten = false;
  #timer: ReturnType<typeof setTimeout> | undefined;
  /** Set by the shell, for the buttons of the states. */
  navigate: (view: View, section?: string) => void = () => {};

  #top(): Queued | Held | undefined {
    let top: Queued | Held | undefined;
    for (const entry of [...this.#queue, ...this.#states.filter((s) => s.up)]) {
      if (!top || entry.order > top.order) top = entry;
    }
    return top;
  }

  /** The message shown in the bar. */
  get current(): Message | StateMessage | null {
    const top = this.#top();
    if (!top) return null;
    return "state" in top ? top.state : top.message;
  }

  /** The states not shown as a message, emergency first. */
  // @req FR-1616, FR-1617
  get signs(): StateMessage[] {
    const current = this.current;
    const rest = this.#states.map((s) => s.state).filter((s) => s !== current);
    return [...rest.filter((s) => s.emergency), ...rest.filter((s) => !s.emergency)];
  }

  // @req FR-1618
  get history(): { active: StateMessage[]; earlier: Message[] } {
    const current = this.current;
    return {
      active: this.#states.map((s) => s.state).sort((a, b) => b.at - a.at),
      earlier: this.#log.filter((m) => m !== current),
    };
  }

  get historyOpen(): boolean {
    return this.#open;
  }

  openHistory(open = true): void {
    this.#open = open;
    if (open) this.#unread = false;
  }

  /** What the operator should do next; returns what withdraws it again. */
  hint(text: string, action?: Action): () => void {
    return this.#post("hint", text, action);
  }

  // @req FR-1615
  confirm(text: string): () => void {
    return this.#post("confirm", text);
  }

  /** Something was not done. */
  error(text: string, action?: Action): () => void {
    return this.#post("error", text, action);
  }

  // @req FR-1613, FR-1614, FR-1615, FR-1617
  #post(kind: "hint" | "confirm" | "error", text: string, action?: Action): () => void {
    return untrack(() => {
      // While the connection is down nothing was done, so nothing says so.
      if (kind === "confirm" && this.#states.some((s) => s.state.id === "connection")) {
        return () => {};
      }
      this.#unread = !this.#open;
      const message: Message = { kind, text, at: Date.now(), ...(action ? { action } : {}) };
      clearTimeout(this.#timer);
      // A confirmation that gave way does not come back; a repeated one shows once.
      const kept = this.#queue.filter(
        ({ message: m }) => m.kind !== "confirm" && !(m.kind === kind && m.text === text),
      );
      this.#giveWay();
      this.#queue = [...kept, { message, order: ++this.#order }];
      // A repeated message moves to the top instead of pushing the others out.
      const others = this.#log.filter((m) => !(m.kind === kind && m.text === text));
      this.#keep([message, ...others], others.length < this.#log.length);
      if (kind === "confirm") this.#timer = setTimeout(() => this.#remove(message), CONFIRM_MS);
      return () => this.#remove(message);
    });
  }

  #remove(message: Message): void {
    untrack(() => {
      this.#queue = this.#queue.filter((q) => q.message !== message);
    });
  }

  /** A state that is no emergency and lost its place stays a sign. */
  #giveWay(): void {
    this.#states = this.#states.map((s) => (s.state.emergency ? s : { ...s, up: false }));
  }

  #keep(log: Message[], repeat = false): void {
    this.#log = log.slice(0, HISTORY_MAX);
    this.#unwritten = true;
    if (repeat && Date.now() - this.#written < REPEAT_WRITE_MS) return;
    this.write();
  }

  /** Writes what the storage of the tab does not hold yet. */
  // @req FR-1618
  write(): void {
    if (!this.#unwritten) return;
    this.#unwritten = false;
    this.#written = Date.now();
    try {
      window.sessionStorage.setItem(
        STORAGE_KEY,
        JSON.stringify(this.#log.map(({ kind, id, text, at }) => ({ kind, id, text, at }))),
      );
    } catch {
      // Without storage the history lasts until the page is loaded again.
    }
  }

  /** The states that hold now; new and grown ones show their message. */
  // @req FR-1616, FR-1617
  setStates(list: StateMessage[]): void {
    untrack(() => {
      const before = new Map(this.#states.map((s) => [s.state.id, s]));
      const raise: string[] = [];
      this.#states = list.map((state) => {
        const old = before.get(state.id);
        before.delete(state.id);
        const grown = state.names?.some((name) => !old?.state.names?.includes(name));
        if (!old || grown) raise.push(state.id);
        return old
          ? { ...old, state: { ...state, at: old.state.at } }
          : { state, order: 0, up: false };
      });
      if (before.size > 0) {
        let log = this.#log;
        for (const { state } of before.values()) {
          log = log.filter((m) => !(m.kind === "state" && m.text === state.text));
          const place = log.findIndex((m) => m.at <= state.at);
          const ended: Message = { kind: "state", id: state.id, text: state.text, at: state.at };
          log.splice(place < 0 ? log.length : place, 0, ended);
        }
        this.#keep(log);
      }
      // The most urgent is raised last: emergencies, and of each the first.
      const urgent = (id: string) => list.find((s) => s.id === id)?.emergency === true;
      for (const id of [
        ...raise.filter((id) => !urgent(id)).reverse(),
        ...raise.filter(urgent).reverse(),
      ]) {
        this.#raise(id);
      }
    });
  }

  #raise(id: string): void {
    this.#unread = !this.#open;
    const emergency = this.#states.find((s) => s.state.id === id)?.state.emergency;
    // An error that nobody pressed away stays; the state is only a sign.
    if (!emergency && this.#queue.some((q) => q.message.kind === "error")) {
      this.#states = this.#states.map((s) => (s.state.id === id ? { ...s, up: false } : s));
      return;
    }
    const top = this.#top();
    // Only a message of the operator's device or an emergency replaces an emergency.
    const below = !emergency && top !== undefined && "state" in top && top.state.emergency;
    const order = below ? top.order - 0.5 : ++this.#order;
    if (!below) this.#giveWay();
    this.#states = this.#states.map((s) => (s.state.id === id ? { ...s, order, up: true } : s));
  }

  /** The shown message pressed. */
  // @req FR-1614, FR-1616
  press(): void {
    const top = this.#top();
    if (!top) return;
    if ("state" in top) {
      this.#states = this.#states.map((s) => (s === top ? { ...s, up: false } : s));
    } else {
      this.#remove(top.message);
    }
  }

  /** A sign pressed: its state shows its message again. */
  showState(id: string): void {
    this.#giveWay();
    this.#states = this.#states.map((s) =>
      s.state.id === id ? { ...s, order: ++this.#order, up: true } : s,
    );
  }

  /** Forgets everything, for tests. */
  reset(): void {
    clearTimeout(this.#timer);
    this.#log = [];
    this.#queue = [];
    this.#states = [];
    this.#open = false;
    this.#unread = false;
    this.#order = 0;
    this.#written = 0;
    this.#unwritten = false;
    this.navigate = () => {};
    try {
      window.sessionStorage.removeItem(STORAGE_KEY);
    } catch {
      // Nothing kept.
    }
  }
}

export const messages = new Messages();
// Some tests load this module without a page.
if (typeof window !== "undefined") {
  window.addEventListener("pagehide", () => messages.write());
}

/** The sign, the names and the button of each state of the show. */
// @req FR-1616
function shown(show: State, kind: Exclude<Notice["kind"], "load">) {
  const open = (label: string, view: View, section: string): Action => ({
    label,
    run: () => messages.navigate(view, section),
  });
  switch (kind) {
    case "fallback":
      return { sign: "Fallback look", emergency: true };
    case "blackout":
      return { sign: "Blackout", emergency: true };
    case "output":
      return {
        sign: "Output off",
        emergency: true,
        action: open("Settings › Output", OUTPUT_TARGET.view, OUTPUT_TARGET.section),
      };
    case "preparing":
      return {
        sign: "Preparing nodes",
        emergency: false,
        action: open("Settings › Master device", "Settings", "Master"),
      };
    case "freeze":
      return { sign: "Freeze", emergency: false };
    case "grandmaster": {
      const percent = percentText(show.grand_master);
      return { sign: `Grand master ${percent}`, percent, emergency: false };
    }
  }
}

/**
 * The states of the table of FR-1616 from the show state, the connection, the
 * seconds left until the fallback look and the node list, most urgent first.
 */
// @req FR-011, FR-076, FR-090, FR-528, FR-838, FR-1481, FR-1616, NFR-072
export function states(
  show: State,
  status?: Status,
  fallbackSeconds: number | null = null,
  nodes?: NodeList,
): StateMessage[] {
  const at = Date.now();
  const list: StateMessage[] = [];
  const add = (state: Omit<StateMessage, "kind" | "at">) =>
    list.push({ ...state, kind: "state", at });
  if (status === "outdated") {
    add({
      id: "connection",
      text: "Connection to the server lost. The values shown may be outdated; reconnecting…",
      sign: "Connection lost",
      emergency: true,
    });
  }
  if (fallbackSeconds !== null) {
    add({
      id: "countdown",
      text: countdownLine(fallbackSeconds),
      sign: `Fallback in ${fallbackSeconds} s`,
      emergency: true,
    });
  }
  for (const { kind, text } of notices(show)) {
    // The notes of opening a project are a hint, no state.
    if (kind !== "load") add({ id: kind, text, ...shown(show, kind) });
  }
  const unrouted = universesWithoutOutput(show, show, nodes);
  if (unrouted.length > 0) {
    const one = unrouted.length === 1;
    const name = `${one ? "Universe" : "Universes"} ${unrouted.join(", ")}`;
    add({
      id: "unrouted",
      text: `${name} ${one ? "has" : "have"} no node: the fixtures there get no light.`,
      sign: name,
      emergency: false,
      names: unrouted.map(String),
      action: {
        label: "Universe settings",
        run: () => messages.navigate("Settings", "Universes"),
      },
    });
  }
  const refused = show.refused_effects ?? [];
  if (refused.length > 0) {
    add({
      id: "refused",
      text: refused.join(" "),
      sign: "Refused effects",
      emergency: false,
      names: refused,
    });
  }
  const flashing = show.flashing_effects ?? [];
  if (flashing.length > 0) {
    add({
      id: "flashing",
      text: `${flashing.join(", ")}: ${FLASH_WARNING}`,
      sign: "Flash warning",
      emergency: false,
      names: flashing,
    });
  }
  return list;
}

/**
 * The signs that fit into `room`, each taking its width, and how many stand
 * behind "+N", which takes `more`. Signs of emergency states are always shown,
 * and so is a sign that alone would stand behind a "+1" no narrower than itself.
 */
// @req FR-1617, FR-1619
function fitSigns<S extends { emergency: boolean }>(
  signs: S[],
  widths: number[],
  room: number,
  more = 0,
): { shown: S[]; more: number } {
  const width = (i: number) => widths[i] ?? 0;
  if (signs.reduce((sum, _, i) => sum + width(i), 0) <= room) return { shown: signs, more: 0 };
  let used = signs.reduce((sum, s, i) => sum + (s.emergency ? width(i) : 0), more);
  let full = false;
  const shown = signs.filter((s, i) => {
    if (s.emergency) return true;
    full ||= used + width(i) > room;
    if (!full) used += width(i);
    return !full;
  });
  const folded = signs.length - shown.length;
  if (folded === 1 && width(signs.findIndex((s) => !shown.includes(s))) <= more) {
    return { shown: signs, more: 0 };
  }
  return { shown, more: folded };
}

/** The widths the bar takes for itself, as in its style. */
const SPACE = {
  wide: { padding: 16, gap: 6, action: 36, more: 34 },
  phone: { padding: 8, gap: 4, action: 22, more: 30 },
};
/**
 * In the compact form: the one button for the history, what each sign saves, and
 * where `many` emergency signs shorten: the message and a sign keep at least this.
 */
const COMPACT = { history: 32, sign: 6, many: 4, message: 40, shortest: 28 };

/** Cuts the widest of `widths` to one common width, until all fit into `room`. */
function shorten(widths: number[], room: number): number[] {
  let widest = Math.max(...widths);
  const cut = () => widths.map((w) => Math.min(w, widest));
  while (widest > COMPACT.shortest && cut().reduce((sum, w) => sum + w, 0) > room) widest--;
  return cut();
}

/**
 * Divides a bar of `width` between the message, the action button (`action`,
 * 0 without one), the signs and "History". The message keeps its part; for it
 * the ordinary signs go behind "+N" first, then the action button shrinks,
 * and it goes when even that is too little. On the phone the last step is
 * `compact`: "+N" and "History" are one button and the signs, whose usual widths
 * are given, have less padding; four or more that still do not fit shorten.
 * `widths` are those of the signs in `shown`. `idle` says there is no message.
 */
// @req FR-1613, FR-1617, FR-1619
export function divideBar<S extends { emergency: boolean; width: number }>(bar: {
  width: number;
  history: number;
  action: number;
  signs: S[];
  phone: boolean;
  idle?: boolean;
}): {
  shown: S[];
  widths: number[];
  more: number;
  action: boolean;
  compact: boolean;
  message: number;
} {
  const { width, history, signs, phone } = bar;
  const { padding, gap, action: shortest, more } = SPACE[phone ? "phone" : "wide"];
  const part = bar.idle ? 0 : phone ? Math.max(140, width * 0.45) : Math.min(260, width * 0.35);
  // What the message, the action and the signs share.
  const room = width - padding - history - gap;
  const taken = (w: number) => (w > 0 ? w + gap : 0);
  const divide = (action: number) => {
    const fitted = fitSigns(
      signs,
      signs.map((s) => taken(s.width)),
      room - part - taken(action),
      taken(more),
    );
    const rest =
      room -
      fitted.shown.reduce((sum, s) => sum + taken(s.width), 0) -
      (fitted.more > 0 ? taken(more) : 0);
    const least = Math.min(action, shortest);
    const button = Math.min(action, Math.max(least, rest - part - gap));
    return { ...fitted, action: action > 0, message: rest - taken(button) };
  };
  let divided = divide(bar.action);
  if (divided.action && divided.message < part) divided = divide(0);
  if (!phone || divided.message >= part) {
    return {
      ...divided,
      widths: divided.shown.map((s) => s.width),
      compact: false,
      message: Math.max(0, divided.message),
    };
  }
  // Every ordinary sign stands behind the one button.
  const shown = signs.filter((s) => s.emergency);
  const free =
    width -
    padding -
    COMPACT.history -
    gap -
    shown.reduce((sum, s) => sum + (taken(s.width) - s.width), 0);
  let widths = shown.map((s) => Math.max(0, s.width - COMPACT.sign));
  if (shown.length >= COMPACT.many) {
    widths = shorten(widths, free - (bar.idle ? 0 : COMPACT.message));
  }
  const message = widths.reduce((rest, w) => rest - w, free);
  return {
    shown,
    widths,
    more: signs.length - shown.length,
    action: false,
    compact: true,
    message: Math.max(0, message),
  };
}

/** Says on this device what a save or recall of the state slot in `sent` did. */
// @req FR-1615
export function slotNotices(sent: ClientMessage[], show: State): void {
  let saved = show.state_saved ?? false;
  for (const message of sent) {
    if (message.type === "SaveState") {
      saved = true;
      messages.confirm("State saved");
    } else if (message.type === "RecallState") {
      messages.confirm(saved ? "State recalled" : "No state saved");
    }
  }
}
