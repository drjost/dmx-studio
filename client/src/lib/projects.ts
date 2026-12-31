// Exporting, importing and switching projects (US-070 to US-074).
import type { ClientMessage } from "../protocol/ClientMessage";
import type { OnClash } from "../protocol/OnClash";
import type { Outputs } from "../protocol/Outputs";
import type { ProjectRow } from "../protocol/ProjectRow";

/** Largest project file the server accepts (NFR-011). */
export const MAX_FILE_BYTES = 50 * 1024 * 1024;

/** Sends a request; `fetch` in the browser, a stand-in in tests. */
export type Post = (url: string, init: RequestInit) => Promise<Response>;

/** Address that downloads the project `name` as a file. */
// @req FR-150
export function exportUrl(name: string): string {
  return `/api/projects/${encodeURIComponent(name)}/file`;
}

/** Uploads a project file; resolves to `null` or to the reason it was refused. */
// @req FR-151, NFR-011
export async function uploadProject(file: Blob, post: Post): Promise<string | null> {
  if (file.size > MAX_FILE_BYTES) {
    return `The file is larger than ${MAX_FILE_BYTES / (1024 * 1024)} MB.`;
  }
  try {
    const response = await post("/api/projects/files", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: file,
    });
    if (response.ok) return null;
    const reason = await response.text();
    return reason || `The server refused the file (${response.status}).`;
  } catch {
    return "The file could not be sent to the server.";
  }
}

/** The question before the switch to another project. */
export const switchQuestion = (name: string): string =>
  `Switch to the project “${name}”? The output fades to its last state.`;

/**
 * The message that switches to `name` after the operator confirmed it, or
 * `null` when `name` is already active or the operator cancelled.
 */
// @req FR-159
export function switchProjectMessage(
  name: string,
  active: string | null,
  ask: (question: string) => boolean,
): ClientMessage | null {
  if (name === active) return null;
  if (!ask(switchQuestion(name))) return null;
  return { type: "SwitchProject", name };
}

// @req FR-153, FR-154, FR-155
export function importProjectMessage(
  fileName: string,
  outputs: Outputs,
  onClash: OnClash | null,
): ClientMessage {
  return { type: "ImportProject", file_name: fileName, outputs, on_clash: onClash };
}

/** Whether the import of `fileName` needs the replace-or-copy question. */
// @req FR-155
export function needsClashQuestion(fileName: string, rows: ProjectRow[]): boolean {
  return rows.some((row) => row.file === fileName && row.stored);
}

// @req FR-161
export function createProjectMessage(name: string): ClientMessage {
  return { type: "CreateProject", name: name.trim() };
}

// @req FR-1631, US-909
export function addDemoMessage(): ClientMessage {
  return { type: "AddDemoProject" };
}

// @req FR-161
export function renameProjectMessage(from: string, to: string): ClientMessage {
  return { type: "RenameProject", from, to: to.trim() };
}

// @req FR-161
export function deleteProjectMessage(name: string): ClientMessage {
  return { type: "DeleteProject", name };
}

// @req FR-164
export function addToLibraryMessage(project: string, typeName: string): ClientMessage {
  return { type: "AddToLibrary", project, type_name: typeName };
}

// @req FR-165
export function switchFadeMessage(seconds: number): ClientMessage {
  return { type: "SetSwitchFade", fade_ms: Math.max(0, Math.round(seconds * 1000)) };
}

/** Which copy of a project is newer, in words, or "" if nothing to say. */
// @req FR-163
export function newerText(row: ProjectRow): string {
  switch (row.newer) {
    case "Stored":
      return "The project on the server is newer than its file.";
    case "File":
      return "The file is newer than the project on the server.";
    case "Same":
      return "The project and its file were changed at the same time.";
    default:
      return "";
  }
}
