// Exporting, importing and switching projects (US-070 to US-074).
/* eslint-disable @typescript-eslint/no-unused-vars -- stubs until US-070 to US-074 are implemented */
import type { ClientMessage } from "../protocol/ClientMessage";
import type { OnClash } from "../protocol/OnClash";
import type { Outputs } from "../protocol/Outputs";
import type { ProjectRow } from "../protocol/ProjectRow";

/** Largest project file the server accepts (NFR-011). */
export const MAX_FILE_BYTES = 50 * 1024 * 1024;

/** Sends a request; `fetch` in the browser, a stand-in in tests. */
export type Post = (url: string, init: RequestInit) => Promise<Response>;

function notImplemented(): never {
  throw new Error("not implemented yet");
}

/** Address that downloads the project `name` as a file. */
export function exportUrl(_name: string): string {
  return notImplemented();
}

/** Uploads a project file; resolves to `null` or to the reason it was refused. */
export function uploadProject(_file: Blob, _post: Post): Promise<string | null> {
  return notImplemented();
}

/**
 * The message that switches to `name` after the operator confirmed it, or
 * `null` when `name` is already active or the operator cancelled.
 */
export function switchProjectMessage(
  _name: string,
  _active: string | null,
  _confirm: (question: string) => boolean,
): ClientMessage | null {
  return notImplemented();
}

export function importProjectMessage(
  _fileName: string,
  _outputs: Outputs,
  _onClash: OnClash | null,
): ClientMessage {
  return notImplemented();
}

/** Whether the import of `fileName` needs the replace-or-copy question. */
export function needsClashQuestion(_fileName: string, _rows: ProjectRow[]): boolean {
  return notImplemented();
}

export function createProjectMessage(_name: string): ClientMessage {
  return notImplemented();
}

export function renameProjectMessage(_from: string, _to: string): ClientMessage {
  return notImplemented();
}

export function deleteProjectMessage(_name: string): ClientMessage {
  return notImplemented();
}

export function addToLibraryMessage(_project: string, _typeName: string): ClientMessage {
  return notImplemented();
}

export function switchFadeMessage(_seconds: number): ClientMessage {
  return notImplemented();
}

/** Which copy of a project is newer, in words, or "" if nothing to say. */
export function newerText(_row: ProjectRow): string {
  return notImplemented();
}
