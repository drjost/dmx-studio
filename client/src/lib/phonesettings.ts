// The sections of Settings as the phone lists them, each with its state in one
// line (US-680, ADR-0135). Free of the DOM.
import type { ScreenContext } from "../screens/context";
import { CHANNEL_TYPES, MIX_RULES } from "./flowfixture";
import { masterView } from "./master";
import { outputState } from "./shell";

/** The sections in the order of the wide layout; the ids are the targets of `open`. */
// @req FR-1200
export const SETTINGS_SECTIONS = [
  { id: "Output", name: "Output" },
  { id: "Master", name: "Master device" },
  { id: "Universes", name: "Universes" },
  { id: "Wifi", name: "Fallback Wi-Fi" },
  { id: "Mix", name: "Mix defaults" },
  { id: "Scenes", name: "Scenes" },
  { id: "Nodes", name: "Nodes" },
  { id: "Network", name: "Network" },
  { id: "Midi", name: "MIDI" },
  { id: "Performance", name: "Performance" },
  { id: "About", name: "About" },
] as const;

export type SettingsSection = (typeof SETTINGS_SECTIONS)[number]["id"];

/** The section a target such as "Output" names, or none: then the list is shown. */
// @req FR-1203
export function settingsSection(target: string | undefined): SettingsSection | undefined {
  return SETTINGS_SECTIONS.find((s) => s.id === target)?.id;
}

const count = (n: number, one: string) => `${n} ${n === 1 ? one : `${one}s`}`;

/** The state of a section in one line, e.g. "On · 2 universes". */
// @req FR-1200
export function settingsState(section: SettingsSection, ctx: ScreenContext): string {
  const { show, nodes, network } = ctx;
  switch (section) {
    case "Output": {
      const words = outputState(show).replace(/^Output /, "");
      return words.charAt(0).toUpperCase() + words.slice(1);
    }
    case "Master":
      return ctx.master.status
        ? masterView(ctx.master.status, ctx.master.previous).label
        : "Connecting …";
    case "Universes": {
      const sent = show.universes.filter((u) => u.route !== null).length;
      const warnings = nodes?.warnings.length ?? 0;
      return `${sent} sent${warnings > 0 ? ` · ⚠ ${count(warnings, "warning")}` : ""}`;
    }
    case "Wifi":
      return "Opens when a Raspberry Pi finds no network";
    case "Mix": {
      const first = CHANNEL_TYPES[0];
      const rule = first && MIX_RULES.find((r) => r.id === show.mix_defaults?.[first.key]);
      return rule ? `${first.name}: ${rule.label}` : "Not offered by this server";
    }
    case "Scenes":
      return show.buttons_save ? "Buttons may save scenes" : "Buttons may not save scenes";
    case "Nodes": {
      if (!nodes) return "Not offered by this server";
      if (nodes.nodes.length === 0) return "No node found yet";
      const away = nodes.nodes.filter((n) => !n.reachable).length;
      const fresh = nodes.nodes.filter((n) => n.new).length;
      return [
        count(nodes.nodes.length, "node"),
        ...(away > 0 ? [`${away} not reachable`] : []),
        ...(fresh > 0 ? [`${fresh} new`] : []),
      ].join(" · ");
    }
    case "Network": {
      const status = network.status;
      if (!status) return "Not offered by this server";
      const port = `port ${status.settings.web_port}`;
      return status.host_name === null ? port : `${status.host_name}.local · ${port}`;
    }
    // @req FR-1507
    case "Performance":
      return "Bytes sent to each device";
    case "About":
      return "Version and licences";
    case "Midi":
      return ctx.midi?.router.attached
        ? count(ctx.midi.router.devices().length, "controller")
        : "Not used on this device";
  }
}
