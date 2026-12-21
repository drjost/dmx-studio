// Logic lives here so it can be tested; main.ts only wires the page.

export function renderStatus(doc: Document, text: string): boolean {
  const el = doc.getElementById("status");
  if (el) {
    el.textContent = text;
  }
  return el !== null;
}
