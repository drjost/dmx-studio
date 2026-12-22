import { describe, expect, it } from "vitest";
import { releaseChannelMessage, rows, setChannelMessage } from "../src/lib/channels";

describe("channel messages", () => {
  // @req US-028, FR-066
  it("sets a channel to a value from 0 to 255", () => {
    expect(setChannelMessage(1, 20, 128)).toEqual({
      type: "SetChannel",
      universe: 1,
      channel: 20,
      value: 128,
    });
    expect(setChannelMessage(1, 20, 300)).toMatchObject({ value: 255 });
    expect(setChannelMessage(1, 20, -4)).toMatchObject({ value: 0 });
    expect(setChannelMessage(1, 20, 12.6)).toMatchObject({ value: 13 });
  });

  // @req US-028, FR-067
  it("releases a channel", () => {
    expect(releaseChannelMessage(2, 5)).toEqual({
      type: "ReleaseChannel",
      universe: 2,
      channel: 5,
    });
  });
});

describe("rows", () => {
  // @req US-028, FR-065
  it("splits 512 values into numbered rows", () => {
    const values = Array.from({ length: 512 }, (_, i) => i % 256);
    const result = rows(values, 16);

    expect(result).toHaveLength(32);
    expect(result[0]?.first).toBe(1);
    expect(result[0]?.values).toHaveLength(16);
    expect(result[31]?.first).toBe(497);
    expect(result[31]?.values[15]).toEqual({ channel: 512, value: 255 });
  });
});
