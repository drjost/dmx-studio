// Smoke test until the first requirement exists. Real tests carry an at-req comment.
// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { VERSION, renderVersion } from "../src/app.js";

describe("app", () => {
  it("has a version", () => {
    expect(VERSION).not.toBe("");
  });

  it("renders the version into the page", () => {
    document.body.innerHTML = '<span id="version"></span>';
    expect(renderVersion(document)).toBe(true);
    expect(document.getElementById("version").textContent).toBe(VERSION);
  });

  it("does nothing without a version element", () => {
    document.body.innerHTML = "";
    expect(renderVersion(document)).toBe(false);
  });
});
