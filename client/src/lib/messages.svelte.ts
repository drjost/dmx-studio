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
/** The room that "+N" takes beside the signs. */
const MORE_WIDTH = 44;

export interface Action {
  label: string;
  run: () => void;
}

export interface Message {
  kind: "hint" | "confirm" | "error" | "state";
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
  #order = 0;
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
      const message: Message = { kind, text, at: Date.now(), ...(action ? { action } : {}) };
      clearTimeout(this.#timer);
      // A confirmation that gave way does not come back; a repeated one shows once.
      const kept = this.#queue.filter(
        ({ message: m }) => m.kind !== "confirm" && !(m.kind === kind && m.text === text),
      );
      this.#giveWay();
      this.#queue = [...kept, { message, order: ++this.#order }];
      this.#keep([message, ...this.#log]);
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

  #keep(log: Message[]): void {
    this.#log = log.slice(0, HISTORY_MAX);
    try {
      window.sessionStorage.setItem(
        STORAGE_KEY,
        JSON.stringify(this.#log.map(({ kind, text, at }) => ({ kind, text, at }))),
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
        const log = [...this.#log];
        for (const { state } of before.values()) {
          const place = log.findIndex((m) => m.at <= state.at);
          const ended: Message = { kind: "state", text: state.text, at: state.at };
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
    const emergency = this.#states.find((s) => s.state.id === id)?.state.emergency;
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
    this.#order = 0;
    this.navigate = () => {};
    try {
      window.sessionStorage.removeItem(STORAGE_KEY);
    } catch {
      // Nothing kept.
    }
  }
}

export const messages = new Messages();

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
    case "grandmaster":
      return { sign: `Grand master ${percentText(show.grand_master)}`, emergency: false };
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
 * The signs that fit into `room`, and how many stand behind "+N". Signs of
 * emergency states are always shown.
 */
// @req FR-1617, FR-1619
export function fitSigns<S extends { emergency: boolean }>(
  signs: S[],
  widths: number[],
  room: number,
): { shown: S[]; more: number } {
  const width = (i: number) => widths[i] ?? 0;
  if (signs.reduce((sum, _, i) => sum + width(i), 0) <= room) return { shown: signs, more: 0 };
  let used = signs.reduce((sum, s, i) => sum + (s.emergency ? width(i) : 0), MORE_WIDTH);
  let full = false;
  const shown = signs.filter((s, i) => {
    if (s.emergency) return true;
    full ||= used + width(i) > room;
    if (!full) used += width(i);
    return !full;
  });
  return { shown, more: signs.length - shown.length };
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
