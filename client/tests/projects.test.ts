import { describe, expect, it, vi } from "vitest";
import type { ProjectRow } from "../src/protocol/ProjectRow";
import {
  MAX_FILE_BYTES,
  addToLibraryMessage,
  createProjectMessage,
  deleteProjectMessage,
  exportUrl,
  importProjectMessage,
  needsClashQuestion,
  newerText,
  renameProjectMessage,
  switchFadeMessage,
  switchProjectMessage,
  uploadProject,
  type Post,
} from "../src/lib/projects";

const gala: ProjectRow = {
  name: "Gala",
  stored: true,
  file: "Gala.dmxstudio.json",
  newer: "Stored",
};
const concert: ProjectRow = {
  name: "Concert",
  stored: false,
  file: "Concert.dmxstudio.json",
  newer: null,
};
const rehearsal: ProjectRow = { name: "Rehearsal", stored: true, file: null, newer: null };
const rows: ProjectRow[] = [gala, concert, rehearsal];

/** A stand-in for `fetch` that answers with `status` and `body`. */
function answering(status: number, body = ""): Post & ReturnType<typeof vi.fn> {
  return vi.fn(async () => new Response(body, { status }));
}

describe("exporting a project", () => {
  // @req US-070, FR-150
  it("downloads the project from its own address", () => {
    expect(exportUrl("Gala")).toBe("/api/projects/Gala/file");
  });

  // @req US-070, FR-150
  it("encodes names with spaces and slashes", () => {
    expect(exportUrl("Gala 2027/28")).toBe("/api/projects/Gala%202027%2F28/file");
  });
});

describe("uploading a project file", () => {
  const file = new Blob(['{"format":"dmx-studio-project"}'], { type: "application/json" });

  // @req US-071, FR-151
  it("posts the file to the server and reports success", async () => {
    const post = answering(201);

    await expect(uploadProject(file, post)).resolves.toBeNull();

    expect(post).toHaveBeenCalledWith(
      "/api/projects/files",
      expect.objectContaining({ method: "POST", body: file }),
    );
  });

  // @req US-071, NFR-011
  it("refuses a file larger than 50 MB without sending it", async () => {
    const post = answering(201);
    const large = { size: MAX_FILE_BYTES + 1 } as Blob;

    await expect(uploadProject(large, post)).resolves.toMatch(/50 MB/);

    expect(post).not.toHaveBeenCalled();
  });

  // @req US-072, FR-158
  it("shows the reason the server gives for a refused file", async () => {
    const post = answering(422, "broken.dmxstudio.json: unexpected end of file");

    await expect(uploadProject(file, post)).resolves.toMatch(/unexpected end of file/);
  });
});

describe("switching projects", () => {
  // @req US-073, FR-159
  it("asks for confirmation naming the project before switching", () => {
    const confirm = vi.fn(() => true);

    const message = switchProjectMessage("Rehearsal", "Gala", confirm);

    expect(confirm).toHaveBeenCalledWith(expect.stringContaining("Rehearsal"));
    expect(message).toEqual({ type: "SwitchProject", name: "Rehearsal" });
  });

  // @req US-073, FR-159
  it("changes nothing when the operator cancels", () => {
    expect(switchProjectMessage("Rehearsal", "Gala", () => false)).toBeNull();
  });

  // @req US-073, FR-159
  it("does not ask when the project is already active", () => {
    const confirm = vi.fn(() => true);

    expect(switchProjectMessage("Gala", "Gala", confirm)).toBeNull();
    expect(confirm).not.toHaveBeenCalled();
  });
});

describe("importing a project file", () => {
  // @req US-071, FR-153, FR-154
  it("sends the file name and the choice of outputs", () => {
    expect(importProjectMessage("Concert.dmxstudio.json", "FromActive", null)).toEqual({
      type: "ImportProject",
      file_name: "Concert.dmxstudio.json",
      outputs: "FromActive",
      on_clash: null,
    });
  });

  // @req US-071, FR-155
  it("asks replace or copy only when the server keeps a project of that name", () => {
    expect(needsClashQuestion("Gala.dmxstudio.json", rows)).toBe(true);
    expect(needsClashQuestion("Concert.dmxstudio.json", rows)).toBe(false);
  });

  // @req US-071, FR-155
  it("sends the answer to the replace-or-copy question", () => {
    expect(importProjectMessage("Gala.dmxstudio.json", "FromFile", "Copy")).toMatchObject({
      on_clash: "Copy",
    });
  });
});

describe("maintaining projects", () => {
  // @req US-074, FR-161
  it("builds the messages that create, rename and delete projects", () => {
    expect(createProjectMessage(" Concert ")).toEqual({ type: "CreateProject", name: "Concert" });
    expect(renameProjectMessage("Gala", " Gala 2027 ")).toEqual({
      type: "RenameProject",
      from: "Gala",
      to: "Gala 2027",
    });
    expect(deleteProjectMessage("Concert")).toEqual({ type: "DeleteProject", name: "Concert" });
  });

  // @req US-074, FR-164
  it("builds the message that adds a fixture type to the library", () => {
    expect(addToLibraryMessage("Gala", "Hazer 2000")).toEqual({
      type: "AddToLibrary",
      project: "Gala",
      type_name: "Hazer 2000",
    });
  });

  // @req US-074, FR-163
  it("says which copy of a project is newer", () => {
    expect(newerText(gala)).toMatch(/server/i);
    expect(newerText({ ...gala, newer: "File" })).toMatch(/file/i);
    expect(newerText(concert)).toBe("");
  });
});

describe("the switch fade time", () => {
  // @req US-073, FR-165
  it("sends the fade time in milliseconds and never below zero", () => {
    expect(switchFadeMessage(2.5)).toEqual({ type: "SetSwitchFade", fade_ms: 2500 });
    expect(switchFadeMessage(-1)).toEqual({ type: "SetSwitchFade", fade_ms: 0 });
  });
});
