// Importing fixture files into the library (US-005, US-016 to US-018, US-125).
import type { Post } from "./projects";

export const FIXTURE_FILE_TYPES = "";
export const MAX_FIXTURE_FILE_BYTES = 0;

export type ImportResult = { imported: boolean; message: string };

export function importUrl(fileName: string): string {
  return fileName;
}

export async function importFixtureFile(file: File, post: Post): Promise<ImportResult> {
  void file;
  void post;
  return { imported: false, message: "" };
}
