// "Go to page" of a button (FR-1062): the page is shown on the device on
// which the button was pressed. The screen that shows pages listens here.

/**
 * A page of the shown layout by name, or the page before or after the shown
 * one; with neither the hidden Session page (FR-1260).
 */
export interface PageRequest {
  page?: string;
  step?: 1 | -1;
}

const listeners = new Set<(request: PageRequest) => void>();

/** Calls `show` for every page a button asks for; the result ends that. */
export function onPageRequest(show: (request: PageRequest) => void): () => void {
  listeners.add(show);
  return () => listeners.delete(show);
}

/** Asks the screen of this device to show the page. */
// @req FR-1062
export function requestPage(request: PageRequest): void {
  for (const show of listeners) show(request);
}
