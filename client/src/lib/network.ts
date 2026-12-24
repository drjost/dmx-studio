// Network settings of the server, changed from a device (US-022).
import type { ClientMessage } from "../protocol/ClientMessage";
import type { NetworkStatus } from "../protocol/NetworkStatus";

/** What the network form holds; an empty output address sends from every interface. */
export interface NetworkForm {
  webPort: number;
  outputAddress: string;
}

// @req FR-045
export function networkForm(status: NetworkStatus): NetworkForm {
  return {
    webPort: status.settings.web_port,
    outputAddress: status.settings.output_address ?? "",
  };
}

/** The message that tries the settings of the form (FR-045, FR-046). */
// @req FR-045
export function networkMessage(form: NetworkForm): ClientMessage {
  const address = form.outputAddress.trim();
  return {
    type: "SetNetwork",
    settings: { web_port: form.webPort, output_address: address === "" ? null : address },
  };
}

/** The page address of the user interface on another web port. */
// @req FR-045
export function addressOnPort(
  location: { protocol: string; hostname: string; pathname: string },
  port: number,
): string {
  const host = location.hostname.includes(":") ? `[${location.hostname}]` : location.hostname;
  return `${location.protocol}//${host}:${port}${location.pathname}`;
}

/**
 * Where this device goes for a change it has not followed yet: the address
 * on the new web port, or `null` if there is no new change.
 */
// @req FR-045
export function followTarget(
  status: NetworkStatus,
  location: { protocol: string; hostname: string; pathname: string },
  followed: number | null,
): string | null {
  if (status.trial === null || status.trial.id === followed) return null;
  return addressOnPort(location, status.settings.web_port);
}

/** The countdown while new settings wait for a device on the new web port. */
// @req FR-046
export function trialText(status: NetworkStatus, elapsedMs: number): string | null {
  if (status.trial === null) return null;
  const left = Math.max(0, Math.ceil((status.trial.revert_in_ms - elapsedMs) / 1000));
  return `New settings: if no device connects through port ${status.settings.web_port}, port ${status.trial.previous.web_port} returns in ${left} s`;
}

/** How the output interface is shown. */
export function interfaceLabel(address: string | null): string {
  return address === null || address === "" ? "every interface" : address;
}

/** The message that announces the server under another name (FR-050). */
// @req FR-050
export function hostNameMessage(name: string): ClientMessage {
  return { type: "SetHostName", name: name.trim() };
}

/** The address of the user interface under the announced name, or `null`. */
// @req FR-050
export function announcedAddress(status: NetworkStatus): string | null {
  if (status.host_name === null) return null;
  const port = status.settings.web_port === 80 ? "" : `:${status.settings.web_port}`;
  return `http://${status.host_name}.local${port}`;
}
