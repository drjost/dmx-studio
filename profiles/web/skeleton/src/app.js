// Pure logic lives here so it can be tested without a browser.
// Rename "app" in package.json to the project's name.

export const VERSION = "0.1.0";

export function renderVersion(doc) {
  const el = doc.getElementById("version");
  if (el) {
    el.textContent = VERSION;
  }
  return el !== null;
}
