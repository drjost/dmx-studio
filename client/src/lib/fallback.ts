// Choosing the fallback look and the output on a hang (US-029, US-030).
import type { ClientMessage } from "../protocol/ClientMessage";
import type { HangOutput } from "../protocol/HangOutput";
import type { Scene } from "../protocol/Scene";

/** The scenes that can be the fallback look, or a hint why there is none. */
// @req FR-069
export function fallbackChoice(scenes: Scene[]): { options: string[]; hint: string | null } {
  const options = scenes.map((s) => s.name);
  return {
    options,
    hint: options.length === 0 ? "Save a scene first; then choose it as the fallback look." : null,
  };
}

// @req FR-069
export function setFallbackMessage(scene: string | null): ClientMessage {
  return { type: "SetFallback", scene };
}

/** The question asked before a scene is deleted. */
// @req FR-084
export function deleteQuestion(scene: string, fallback: string | null): string {
  return scene === fallback
    ? `Delete the scene "${scene}"? It is the fallback look; afterwards no fallback look is chosen.`
    : `Delete the scene "${scene}"?`;
}

// @req FR-083
export function setHangOutputMessage(output: HangOutput): ClientMessage {
  return { type: "SetHangOutput", output };
}
