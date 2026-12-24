import { describe, expect, it } from "vitest";
import { artNetLabel, oneBasedHint, subnetWarning } from "../src/lib/artnet";

const eth0 = { name: "eth0", address: "192.168.1.20", prefix: 24 };

describe("Art-Net universes", () => {
  // @req US-054, FR-134
  it("shows universe 0 with net, sub-net and universe and the number of nodes counting from 1", () => {
    expect(artNetLabel(0)).toBe("0 (0:0:0)");
    expect(oneBasedHint(0)).toContain("universe 1");
  });

  // @req US-054, FR-134
  it("splits a higher Port-Address into net, sub-net and universe", () => {
    expect(artNetLabel(257)).toBe("257 (1:0:1)");
  });
});

describe("targets in another subnet", () => {
  // @req US-054, FR-135
  it("warns with the universe, the target and the network", () => {
    const warning = subnetWarning(4, "2.0.0.10", eth0);

    expect(warning).toContain("universe 4");
    expect(warning).toContain("2.0.0.10");
    expect(warning).toContain("eth0");
  });

  // @req US-054, FR-135
  it("does not warn for a target in the network for DMX output", () => {
    expect(subnetWarning(4, "192.168.1.51", eth0)).toBeNull();
    expect(artNetLabel(1)).toBe("1 (0:0:1)");
  });
});
