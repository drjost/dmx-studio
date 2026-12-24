import { describe, expect, it, vi } from "vitest";
import {
  FIXTURE_FILE_TYPES,
  MAX_FIXTURE_FILE_BYTES,
  importFixtureFile,
  importUrl,
} from "../src/lib/imports";
import type { Post } from "../src/lib/projects";

/** A stand-in for `fetch` that answers with `status` and `body`. */
function answering(status: number, body = ""): Post & ReturnType<typeof vi.fn> {
  return vi.fn(async () => new Response(body, { status }));
}

const spot = new File(['{"name":"Spot 60"}'], "spot-60.json", { type: "application/json" });

describe("importing a fixture file", () => {
  // @req US-005, FR-021, FR-022, FR-023, FR-024
  it("offers the files of Open Fixture Library, GDTF, QLC+ and DMXControl 3", () => {
    expect(FIXTURE_FILE_TYPES.split(",")).toEqual([".json", ".gdtf", ".qxf", ".xml"]);
  });

  // @req US-005, FR-021
  it("sends the file under its name and names the imported fixture type", async () => {
    const post = answering(
      201,
      JSON.stringify({
        manufacturer: "Example Lights",
        name: "Spot 60",
        version: null,
        changed: false,
      }),
    );

    const result = await importFixtureFile(spot, post);

    expect(post).toHaveBeenCalledWith(
      "/api/library/files/spot-60.json",
      expect.objectContaining({ method: "POST", body: spot }),
    );
    expect(result).toEqual({
      imported: true,
      message: 'Imported "Spot 60" by Example Lights from spot-60.json.',
    });
  });

  // @req US-005, FR-025
  it("shows the file name and the reason the server gives for a refused file", async () => {
    const post = answering(422, "spot-60.json: the file describes no mode");

    const result = await importFixtureFile(spot, post);

    expect(result).toEqual({
      imported: false,
      message: "spot-60.json: the file describes no mode",
    });
  });

  // @req US-125, FR-025, NFR-011
  it("refuses a file larger than 50 MB without sending it and names the file", async () => {
    const post = answering(201);
    const large = { name: "huge.gdtf", size: MAX_FIXTURE_FILE_BYTES + 1 } as File;

    const result = await importFixtureFile(large, post);

    expect(result.imported).toBe(false);
    expect(result.message).toMatch(/^huge\.gdtf: .*50 MB/);
    expect(post).not.toHaveBeenCalled();
  });

  // @req US-125, FR-025
  it("names the file when the server cannot be reached", async () => {
    const post: Post = vi.fn(async () => {
      throw new TypeError("offline");
    });

    const result = await importFixtureFile(spot, post);

    expect(result).toEqual({
      imported: false,
      message: "spot-60.json: the file could not be sent to the server.",
    });
  });

  // @req FR-021
  it("encodes the file name in the address", () => {
    expect(importUrl("Example Lights@Wash 19.gdtf")).toBe(
      "/api/library/files/Example%20Lights%40Wash%2019.gdtf",
    );
  });
});
