// Saving, maintaining and recalling scenes (US-006, US-007).
import type { ClientMessage } from "../protocol/ClientMessage";
import type { Scene } from "../protocol/Scene";

/** Why the scene cannot be saved yet, or `null` if it can. */
// @req FR-012
export function saveError(name: string, selection: number[]): string | null {
  if (name.trim() === "") return "Enter a name for the scene.";
  if (selection.length === 0) return "Select at least one fixture for the scene.";
  return null;
}

/** Whether saving under `name` replaces an existing scene. */
// @req FR-015
export function overwrites(name: string, scenes: Scene[]): boolean {
  const trimmed = name.trim();
  return scenes.some((s) => s.name === trimmed);
}

// @req FR-012
export function saveSceneMessage(
  name: string,
  selection: number[],
  fadeSeconds: number,
): ClientMessage {
  const fade_ms = Math.max(0, Math.round(fadeSeconds * 1000));
  return { type: "SaveScene", name: name.trim(), fixtures: selection, fade_ms };
}

// @req FR-015
export function renameSceneMessage(from: string, to: string): ClientMessage {
  return { type: "RenameScene", from, to: to.trim() };
}

// @req FR-015
export function deleteSceneMessage(name: string): ClientMessage {
  return { type: "DeleteScene", name };
}

// @req FR-013
export function recallSceneMessage(name: string): ClientMessage {
  return { type: "RecallScene", name };
}
