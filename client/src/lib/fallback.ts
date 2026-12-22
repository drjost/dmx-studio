// Choosing the fallback look and the output on a hang (US-029, US-030).
/* eslint-disable @typescript-eslint/no-unused-vars -- stubs until US-029 and US-030 are implemented */
import type { ClientMessage } from "../protocol/ClientMessage";
import type { HangOutput } from "../protocol/HangOutput";
import type { Scene } from "../protocol/Scene";

/** The scenes that can be the fallback look, or a hint why there is none. */
export function fallbackChoice(_scenes: Scene[]): { options: string[]; hint: string | null } {
  throw new Error("not implemented yet");
}

export function setFallbackMessage(_scene: string | null): ClientMessage {
  throw new Error("not implemented yet");
}

/** The question asked before a scene is deleted. */
export function deleteQuestion(_scene: string, _fallback: string | null): string {
  throw new Error("not implemented yet");
}

export function setHangOutputMessage(_output: HangOutput): ClientMessage {
  throw new Error("not implemented yet");
}
