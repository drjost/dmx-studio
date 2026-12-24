/**
 * A deep copy of data from the protocol. `structuredClone` refuses the
 * reactive proxies that the views hand over, so a copy of what is on screen
 * goes through JSON, which the protocol data survives unchanged.
 */
export function cloneData<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}
