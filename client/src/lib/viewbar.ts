// What the view bar keeps (ADR-0126): the chosen sub-view and the open
// panels of each view on this device, and the search texts while the app runs.

const get = (key: string): string | null => {
  try {
    return window.localStorage.getItem(key);
  } catch {
    return null;
  }
};

const set = (key: string, value: string) => {
  try {
    window.localStorage.setItem(key, value);
  } catch {
    // Without storage the choice lasts until the view is left.
  }
};

/** The sub-view the view showed last on this device, or `null`. */
// @req FR-1082
export const storedTab = (view: string): string | null => get(`dmx.viewbar.${view}.tab`);

// @req FR-1082
export const storeTab = (view: string, tab: string) => set(`dmx.viewbar.${view}.tab`, tab);

/**
 * Whether a panel beside the content is open, `fallback` until the operator
 * has toggled it. Only panels beside the content are kept: drawers and sheets
 * start closed.
 */
// @req FR-1087
export function panelOpen(view: string, side: "left" | "right", fallback: boolean): boolean {
  const kept = get(`dmx.viewbar.${view}.${side}`);
  return kept === null ? fallback : kept === "open";
}

// @req FR-1087
export const storePanel = (view: string, side: "left" | "right", open: boolean) =>
  set(`dmx.viewbar.${view}.${side}`, open ? "open" : "closed");

/** The panel open at the right where a view has several, or `""`. */
// @req FR-1087, FR-1094
export const storedRight = (view: string): string => get(`dmx.viewbar.${view}.right`) ?? "";

// @req FR-1087, FR-1094
export const storeRight = (view: string, panel: string) => set(`dmx.viewbar.${view}.right`, panel);

const searches = new Map<string, string>();

/** The search text of a sub-view, kept until the operator clears it. */
// @req FR-1083
export const searchText = (subview: string): string => searches.get(subview) ?? "";

// @req FR-1083
export const keepSearch = (subview: string, text: string) => void searches.set(subview, text);

export const forgetSearches = () => searches.clear();
