// Output settings of the universes (US-021).
import type { ClientMessage } from "../protocol/ClientMessage";
import type { RouteSetting } from "../protocol/RouteSetting";
import type { UniverseState } from "../protocol/UniverseState";

export type Protocol = "none" | "ArtNet" | "Sacn";

/** What the settings form of one universe holds. */
export interface RouteForm {
  protocol: Protocol;
  target: string;
  portAddress: number;
  sacnUniverse: number;
  priority: number;
}

/** Universes offered on the settings page: 1 to 4 (NFR-001) and every one in use. */
export function universesToShow(universes: UniverseState[]): number[] {
  const numbers = new Set([1, 2, 3, 4, ...universes.map((u) => u.universe)]);
  return [...numbers].sort((a, b) => a - b);
}

/** What the operator types as Art-Net target to send to the listening nodes. */
export const AUTO = "auto";

/** The Art-Net route for what was typed as target: `auto`, one address, or several separated by commas. */
// @req FR-133, FR-137
function artNetRoute(target: string, portAddress: number): RouteSetting {
  if (target.toLowerCase() === AUTO) {
    return { protocol: "ArtNetAuto", port_address: portAddress };
  }
  const targets = target
    .split(",")
    .map((t) => t.trim())
    .filter((t) => t !== "");
  if (targets.length > 1) {
    return { protocol: "ArtNetMany", targets, port_address: portAddress };
  }
  return { protocol: "ArtNet", target, port_address: portAddress };
}

// @req FR-048
export function formFor(universe: number, route: RouteSetting | null): RouteForm {
  const form: RouteForm = {
    protocol: "none",
    target: "",
    portAddress: universe - 1,
    sacnUniverse: universe,
    priority: 100,
  };
  if (route?.protocol === "ArtNet") {
    return { ...form, protocol: "ArtNet", target: route.target, portAddress: route.port_address };
  }
  if (route?.protocol === "ArtNetAuto") {
    return { ...form, protocol: "ArtNet", target: AUTO, portAddress: route.port_address };
  }
  if (route?.protocol === "ArtNetMany") {
    return {
      ...form,
      protocol: "ArtNet",
      target: route.targets.join(", "),
      portAddress: route.port_address,
    };
  }
  if (route?.protocol === "Sacn") {
    return {
      ...form,
      protocol: "Sacn",
      target: route.target ?? "",
      sacnUniverse: route.universe,
      priority: route.priority,
    };
  }
  return form;
}

// @req FR-044
export function assignMessage(universe: number, form: RouteForm): ClientMessage {
  const target = form.target.trim();
  switch (form.protocol) {
    case "ArtNet":
      return { type: "Assign", universe, route: artNetRoute(target, form.portAddress) };
    case "Sacn":
      return {
        type: "Assign",
        universe,
        route: {
          protocol: "Sacn",
          universe: form.sacnUniverse,
          priority: form.priority,
          target: target === "" ? null : target,
        },
      };
    default:
      return { type: "Assign", universe, route: null };
  }
}

// @req FR-048
export function describeRoute(route: RouteSetting | null): string {
  if (route === null) return "not sent";
  if (route.protocol === "ArtNet") {
    return `Art-Net universe ${route.port_address} to ${route.target}`;
  }
  if (route.protocol === "ArtNetAuto") {
    return `Art-Net universe ${route.port_address} to the nodes that listen to it`;
  }
  if (route.protocol === "ArtNetMany") {
    return `Art-Net universe ${route.port_address} to ${route.targets.join(", ")}`;
  }
  const to = route.target === null ? "multicast" : `to ${route.target}`;
  return `sACN universe ${route.universe}, priority ${route.priority}, ${to}`;
}
