// Smoke test until the first requirement exists. Real tests carry an at-req comment.
import { describe, expect, it } from "vitest";
import { renderStatus } from "../src/app";

describe("renderStatus", () => {
  it("shows the text in the status element", () => {
    document.body.innerHTML = '<p id="status"></p>';
    expect(renderStatus(document, "Connected")).toBe(true);
    expect(document.getElementById("status")?.textContent).toBe("Connected");
  });

  it("does nothing without a status element", () => {
    document.body.innerHTML = "";
    expect(renderStatus(document, "Connected")).toBe(false);
  });
});
