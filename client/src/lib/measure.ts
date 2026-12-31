/** Attaches `read` to an element: now and whenever its size changes. */
export function measured(read: (node: HTMLElement) => void) {
  return (node: HTMLElement) => {
    // Test DOMs have no layout and no observer.
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(() => read(node));
    observer.observe(node);
    return () => observer.disconnect();
  };
}
