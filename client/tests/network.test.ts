import { describe, expect, it } from "vitest";
import {
  addressOnPort,
  announcedAddress,
  hostNameMessage,
  followTarget,
  interfaceLabel,
  networkForm,
  networkMessage,
  trialText,
} from "../src/lib/network";
import type { NetworkStatus } from "../src/protocol/NetworkStatus";

const kept: NetworkStatus = {
  settings: { web_port: 8080, output_address: null },
  trial: null,
  addresses: ["127.0.0.1", "192.168.1.10", "10.0.0.5"],
  host_name: "dmx-studio",
  reverted: false,
};

const trying: NetworkStatus = {
  ...kept,
  settings: { web_port: 9000, output_address: "10.0.0.5" },
  trial: { id: 3, previous: kept.settings, revert_in_ms: 60000 },
};

const page = { protocol: "http:", hostname: "dmx-studio.local", pathname: "/" };

describe("network settings form", () => {
  // @req US-022, FR-045
  it("starts with the current settings", () => {
    expect(networkForm(trying)).toEqual({ webPort: 9000, outputAddress: "10.0.0.5" });
    expect(networkForm(kept)).toEqual({ webPort: 8080, outputAddress: "" });
  });

  // @req US-022, FR-045
  it("tries the web port and the output interface of the form", () => {
    expect(networkMessage({ webPort: 9000, outputAddress: " 10.0.0.5 " })).toEqual({
      type: "SetNetwork",
      settings: { web_port: 9000, output_address: "10.0.0.5" },
    });
    expect(networkMessage({ webPort: 8080, outputAddress: "" })).toEqual({
      type: "SetNetwork",
      settings: { web_port: 8080, output_address: null },
    });
  });

  // @req FR-045
  it("names the output interface", () => {
    expect(interfaceLabel(null)).toBe("every interface");
    expect(interfaceLabel("10.0.0.5")).toBe("10.0.0.5");
  });
});

describe("following a change", () => {
  // @req US-022, FR-045
  it("opens the user interface on the new web port", () => {
    expect(followTarget(trying, page, null)).toBe("http://dmx-studio.local:9000/");
  });

  // @req FR-045
  it("follows each change only once and nothing without a change", () => {
    expect(followTarget(trying, page, 3)).toBeNull();
    expect(followTarget(kept, page, null)).toBeNull();
  });

  // @req FR-045
  it("keeps brackets around an IPv6 address", () => {
    expect(addressOnPort({ protocol: "http:", hostname: "fe80::1", pathname: "/" }, 9000)).toBe(
      "http://[fe80::1]:9000/",
    );
  });
});

describe("trial countdown", () => {
  // @req US-022, FR-046
  it("counts down to the return of the previous web port", () => {
    expect(trialText(trying, 15000)).toBe(
      "New settings: if no device connects through port 9000, port 8080 returns in 45 s",
    );
    expect(trialText(trying, 70000)).toContain("returns in 0 s");
    expect(trialText(kept, 0)).toBeNull();
  });
});

describe("host name", () => {
  // @req US-023, FR-050
  it("renames the server", () => {
    expect(hostNameMessage(" stage-left ")).toEqual({ type: "SetHostName", name: "stage-left" });
  });

  // @req US-023, FR-050
  it("shows the address under the announced name", () => {
    expect(announcedAddress(kept)).toBe("http://dmx-studio.local:8080");
    expect(announcedAddress({ ...kept, settings: { web_port: 80, output_address: null } })).toBe(
      "http://dmx-studio.local",
    );
    expect(announcedAddress({ ...kept, host_name: null })).toBeNull();
  });
});
