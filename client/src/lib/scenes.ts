// Saving, maintaining and recalling scenes (US-006, US-007).
/* eslint-disable @typescript-eslint/no-unused-vars -- stubs until US-006 and US-007 are implemented */
import type { ClientMessage } from "../protocol/ClientMessage";
import type { Scene } from "../protocol/Scene";

/** Why the scene cannot be saved yet, or `null` if it can. */
export function saveError(_name: string, _selection: number[]): string | null {
  throw new Error("not implemented yet");
}

/** Whether saving under `name` replaces an existing scene. */
export function overwrites(_name: string, _scenes: Scene[]): boolean {
  throw new Error("not implemented yet");
}

export function saveSceneMessage(
  _name: string,
  _selection: number[],
  _fadeSeconds: number,
): ClientMessage {
  throw new Error("not implemented yet");
}

export function renameSceneMessage(_from: string, _to: string): ClientMessage {
  throw new Error("not implemented yet");
}

export function deleteSceneMessage(_name: string): ClientMessage {
  throw new Error("not implemented yet");
}

export function recallSceneMessage(_name: string): ClientMessage {
  throw new Error("not implemented yet");
}
