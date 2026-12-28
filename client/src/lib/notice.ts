// Short notices of this device, such as "State saved" (FR-1409), and what the
// state slot has to say about the messages a button or MIDI input sends.
import type { ClientMessage } from "../protocol/ClientMessage";
import type { State } from "../protocol/State";

/** How long a notice is shown. */
export const NOTICE_MS = 2000;

type Listener = (text: string) => void;

const listeners = new Set<Listener>();

/** Calls `listener` with every notice until the returned function is called. */
export function onNotice(listener: Listener): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

/** Says on this device what a save or recall of the state slot in `messages` did. */
// @req FR-1409
export function slotNotices(messages: ClientMessage[], show: State): void {
  let saved = show.state_saved ?? false;
  for (const message of messages) {
    let text: string;
    if (message.type === "SaveState") {
      saved = true;
      text = "State saved";
    } else if (message.type === "RecallState") {
      text = saved ? "State recalled" : "No state saved";
    } else {
      continue;
    }
    for (const listener of listeners) listener(text);
  }
}
