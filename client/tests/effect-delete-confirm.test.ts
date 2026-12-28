// Deleting an effect from its menu asks in the page, and the answer reaches
// the server although the question stands outside the menu (FR-1485).
import { flushSync, mount, unmount } from "svelte";
import { expect, it } from "vitest";
import EffectsScreen from "../src/screens/EffectsScreen.svelte";
import type { ScreenContext } from "../src/screens/context";
import { make, state } from "./fixtures/effectscreen";
import { button, must } from "./fixtures/dom";

// @req US-830, FR-1485
it("deletes an effect after the in-page question", () => {
  const sent: unknown[] = [];
  const running = make({});
  const app = mount(EffectsScreen, {
    target: document.body,
    props: {
      ctx: {
        show: state([running], {}),
        send: (m: unknown) => sent.push(m),
        connected: true,
        panels: "side",
        section: undefined,
      } as unknown as ScreenContext,
    },
  });
  flushSync();
  must(document.querySelector("button.title[aria-expanded]") as HTMLButtonElement).click();
  flushSync();
  button("Delete", must(document.querySelector(".pop"))).click();
  flushSync();
  const asked = must(document.querySelector('[role="alertdialog"]'));
  const yes = button("Delete", asked);
  // The menu closes on a pointer down outside it; the question must not count.
  yes.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
  flushSync();
  yes.click();
  flushSync();
  expect(sent).toContainEqual({ type: "RemoveEffectInstance", name: running.name });
  unmount(app);
});
