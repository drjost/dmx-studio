// Importing fixture files into the library (US-005, US-016 to US-018, US-125).
import type { FixtureKey } from "../protocol/FixtureKey";
import type { Post } from "./projects";

/** The file types the import offers: OFL, GDTF, QLC+ and DMXControl 3. */
// @req FR-021, FR-022, FR-023, FR-024
export const FIXTURE_FILE_TYPES = ".json,.gdtf,.qxf,.xml";

/** Largest fixture file the server accepts (NFR-011). */
export const MAX_FIXTURE_FILE_BYTES = 50 * 1024 * 1024;

/** The outcome of an import, as the operator reads it. */
export type ImportResult = { imported: boolean; message: string };

/** Address that imports the fixture file `fileName` (ADR-0037). */
// @req FR-021
export function importUrl(fileName: string): string {
  return `/api/library/files/${encodeURIComponent(fileName)}`;
}

/**
 * Sends a fixture file to the library of the server; the message names the
 * imported fixture type, or the file and the reason it was refused.
 */
// @req FR-021, FR-022, FR-023, FR-024, FR-025, NFR-011
export async function importFixtureFile(file: File, post: Post): Promise<ImportResult> {
  const refused = (reason: string): ImportResult => ({
    imported: false,
    message: `${file.name}: ${reason}`,
  });
  if (file.size > MAX_FIXTURE_FILE_BYTES) {
    return refused(`the file is larger than ${MAX_FIXTURE_FILE_BYTES / (1024 * 1024)} MB.`);
  }
  let response: Response;
  try {
    response = await post(importUrl(file.name), {
      method: "POST",
      headers: { "Content-Type": "application/octet-stream" },
      body: file,
    });
  } catch {
    return refused("the file could not be sent to the server.");
  }
  const text = await response.text();
  if (!response.ok) {
    return text
      ? { imported: false, message: text }
      : refused(`the server refused the file (${response.status}).`);
  }
  try {
    const key = JSON.parse(text) as FixtureKey;
    const by = key.manufacturer ? ` by ${key.manufacturer}` : "";
    return { imported: true, message: `Imported "${key.name}"${by} from ${file.name}.` };
  } catch {
    return { imported: true, message: `Imported ${file.name}.` };
  }
}
