// Settings > Output: the frame rate and Sparse send, in the wide layout and on
// the phone (US-670).
import { flushSync, mount, unmount } from "svelte";
import { afterEach, describe, expect, it } from "vitest";
import type { ClientMessage } from "../src/protocol/ClientMessage";
import type { State } from "../src/protocol/State";
import OutputSettings from "../src/screens/settings/OutputSettings.svelte";
import { show } from "./fixtures/show";

let view: object | undefined;
let sent: ClientMessage[] = [];

function render(state: Partial<State> = {}) {
  sent = [];
  view = mount(OutputSettings, {
    target: document.body,
    props: { show: show(state), send: (m: ClientMessage) => sent.push(m) },
  });
  flushSync();
}

afterEach(() => {
  if (view) void unmount(view);
  view = undefined;
  document.body.innerHTML = "";
});

const rate = () => document.querySelector("select") as HTMLSelectElement;
const sparse = () =>
  [...document.querySelectorAll("button")].find((b) =>
    b.textContent?.includes("Sparse send"),
  ) as HTMLButtonElement;

describe("Settings > Output", () => {
  // @req FR-1180, FR-1202
  it("offers the four frame rates and sends the chosen one", () => {
    render({ frame_rate: 40 });
    expect([...rate().options].map((o) => o.value)).toEqual(["25", "30", "40", "44"]);
    expect(rate().value).toBe("40");

    rate().value = "25";
    rate().dispatchEvent(new Event("change", { bubbles: true }));
    flushSync();

    expect(sent).toEqual([{ type: "SetFrameRate", frame_rate: 25 }]);
  });

  // @req FR-1182, FR-1202
  it("switches Sparse send on and off", () => {
    render({ sparse_send: false });
    expect(sparse().getAttribute("aria-pressed")).toBe("false");
    sparse().click();
    expect(sent).toEqual([{ type: "SetSparseSend", on: true }]);

    if (view) void unmount(view);
    document.body.innerHTML = "";
    render({ sparse_send: true });
    expect(sparse().textContent).toContain("on");
    sparse().click();
    expect(sent).toEqual([{ type: "SetSparseSend", on: false }]);
  });
});
