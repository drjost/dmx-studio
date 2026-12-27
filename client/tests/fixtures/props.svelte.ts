// Properties of a mounted component that a test changes as its parent would.
export function liveProps<T extends object>(initial: T): T {
  const props = $state(initial);
  return props;
}
