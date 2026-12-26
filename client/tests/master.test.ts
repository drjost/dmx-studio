import { describe, expect, it, vi } from "vitest";
import {
  DEVICE_ID_KEY,
  ScreenKeeper,
  countdownText,
  deviceId,
  masterTimeoutLabel,
  masterTimeoutMessage,
  masterView,
  prepareNodesMessage,
  randomDeviceId,
  type MasterStatus,
} from "../src/lib/master";

function status(master: boolean, fallback_in_ms: number | null = null): MasterStatus {
  return { type: "Master", master, fallback_in_ms };
}

function memoryStorage() {
  const items = new Map<string, string>();
  return {
    getItem: (key: string) => items.get(key) ?? null,
    setItem: (key: string, value: string) => void items.set(key, value),
    items,
  };
}

describe("device ID", () => {
  // @req FR-079
  it("is created once and kept in the browser", () => {
    const storage = memoryStorage();
    const random = vi.fn(() => "3f2a9c");

    const first = deviceId(storage, random);
    const second = deviceId(storage, random);

    expect(first).toBe("3f2a9c");
    expect(second).toBe("3f2a9c");
    expect(random).toHaveBeenCalledTimes(1);
    expect(storage.items.get(DEVICE_ID_KEY)).toBe("3f2a9c");
  });

  // @req FR-079
  it("is made without randomUUID when the page is opened over plain HTTP", () => {
    const plainHttp = {
      getRandomValues: <T extends ArrayBufferView | null>(array: T): T => {
        if (array instanceof Uint8Array) array.fill(0xab);
        return array;
      },
    };

    const id = randomDeviceId(plainHttp);

    expect(id).toMatch(/^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
    expect(randomDeviceId(plainHttp)).toBe(id);
  });

  // @req FR-079
  it("uses randomUUID where the browser offers it", () => {
    const secure = { getRandomValues: vi.fn(), randomUUID: () => "from-uuid" };

    expect(randomDeviceId(secure as never)).toBe("from-uuid");
    expect(secure.getRandomValues).not.toHaveBeenCalled();
  });
});

describe("master role", () => {
  // @req US-031, FR-073
  it("shows the master device that it is the master device", () => {
    const view = masterView(status(true), null);

    expect(view.label).toMatch(/this device is the master device/i);
    expect(view.takeOver).toBeNull();
    expect(view.notice).toBeNull();
  });

  // @req US-031, FR-073
  it("offers every other device to become the master device", () => {
    const view = masterView(status(false), null);

    expect(view.label).toMatch(/not the master device/i);
    expect(view.takeOver).toEqual({ type: "TakeMaster" });
  });

  // @req US-031, FR-074
  it("tells the previous master device that it lost the role", () => {
    const view = masterView(status(false), status(true));

    expect(view.notice).toMatch(/lost the master role/i);
    expect(masterView(status(false), status(false)).notice).toBeNull();
  });
});

describe("countdown", () => {
  // @req US-032, FR-076
  it("shows the seconds left until the fallback look and counts down", () => {
    expect(countdownText(status(false, 30_000), 0)).toMatch(/fallback look in 30 s/i);
    expect(countdownText(status(false, 30_000), 4_200)).toMatch(/fallback look in 26 s/i);
    expect(countdownText(status(false, 30_000), 40_000)).toMatch(/fallback look in 0 s/i);
    expect(countdownText(status(false, null), 0)).toBeNull();
  });
});

describe("master timeout", () => {
  // @req US-032, FR-078, FR-082
  it("shows the timeout in seconds, minutes or as off", () => {
    expect(masterTimeoutLabel(30)).toBe("30 s");
    expect(masterTimeoutLabel(90)).toBe("1 min 30 s");
    expect(masterTimeoutLabel(600)).toBe("10 min");
    expect(masterTimeoutLabel(null)).toBe("Off");
  });

  // @req US-032, FR-078
  it("accepts 5 seconds to 10 minutes and off", () => {
    for (const seconds of [5, 600, null]) {
      expect(masterTimeoutMessage(seconds)).toEqual({
        message: { type: "SetMasterTimeout", timeout_s: seconds },
      });
    }
  });

  // @req US-032, FR-078
  it("refuses 4 seconds and 11 minutes and names the range", () => {
    for (const seconds of [4, 660]) {
      const result = masterTimeoutMessage(seconds);
      expect(result).toHaveProperty("error");
      const error = "error" in result ? result.error : "";
      expect(error).toMatch(/5 seconds/);
      expect(error).toMatch(/10 minutes/);
    }
  });
});

describe("preparing the DMX nodes", () => {
  // @req US-033, FR-081
  it("starts and ends the preparation when a fallback look is chosen", () => {
    expect(prepareNodesMessage("Work light", true)).toEqual({
      message: { type: "PrepareNodes", active: true },
    });
    expect(prepareNodesMessage("Work light", false)).toEqual({
      message: { type: "PrepareNodes", active: false },
    });
  });

  // @req US-033, FR-081
  it("says that a fallback look has to be chosen first", () => {
    const result = prepareNodesMessage(null, true);

    expect("error" in result && result.error).toMatch(/fallback look has to be chosen first/i);
  });
});

describe("screen of the master device", () => {
  function fakeWakeLock() {
    const release = vi.fn(() => Promise.resolve());
    const request = vi.fn((type: "screen") => {
      void type;
      return Promise.resolve({ release });
    });
    return { request, release };
  }

  // @req US-031, FR-092
  it("stays on while the device is the master device and shows the user interface", async () => {
    const lock = fakeWakeLock();
    const keeper = new ScreenKeeper(lock);

    await keeper.update(true, true);
    await keeper.update(true, true);

    expect(lock.request).toHaveBeenCalledTimes(1);
    expect(lock.request).toHaveBeenCalledWith("screen");
    expect(lock.release).not.toHaveBeenCalled();
  });

  // @req US-031, FR-092
  it("may switch off again when the device loses the master role", async () => {
    const lock = fakeWakeLock();
    const keeper = new ScreenKeeper(lock);
    await keeper.update(true, true);

    await keeper.update(false, true);

    expect(lock.release).toHaveBeenCalledTimes(1);
  });

  // @req US-031, FR-092
  it("is kept on again when the user interface comes back into view", async () => {
    const lock = fakeWakeLock();
    const keeper = new ScreenKeeper(lock);
    await keeper.update(true, true);
    await keeper.update(true, false);

    await keeper.update(true, true);

    expect(lock.request).toHaveBeenCalledTimes(2);
  });

  // @req FR-092
  it("never asks a device that is not the master device", async () => {
    const lock = fakeWakeLock();
    const keeper = new ScreenKeeper(lock);

    await keeper.update(false, true);
    await keeper.update(true, true);

    expect(lock.request).toHaveBeenCalledTimes(1);
  });
});
