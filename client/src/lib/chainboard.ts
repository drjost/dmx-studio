// How the Animations screen draws the device chain as on the prototype board
// Devices: an icon and a colour per device, the value text of a parameter and
// the tree of the parameter picker (ADR-0061, ADR-0093). The engine computes;
// this module only chooses looks and words.
import type { Chain } from "../protocol/Chain";
import type { Device } from "../protocol/Device";
import type { Param } from "../protocol/Param";
import { kindLabel, parameters, paramValue, speedLabel, type ParamControl } from "./chains";

/** The colour of each kind of device. */
export const KIND_COLOURS = {
  animation: "#3fb8af",
  movement: "#b57cf0",
  effect: "#ff7a90",
  script: "#e0c341",
} as const;

/** The icon path (24 x 24) of each entry of the device browser. */
// @req FR-462
export const BROWSER_ICONS: Record<string, string> = {
  Sine: "M2 12c2.5-7 5-7 7.5 0s5 7 7.5 0 3.5-5 5-3",
  Saw: "M3 18L11 6v12l8-12v12",
  Triangle: "M2 18l5-12 5 12 5-12 5 12",
  Square: "M3 17h4V7h5v10h5V7h4",
  Steps: "M3 18h4v-8h4v4h4V6h4v12",
  Random: "M3 14l3-6 3 9 3-12 3 8 3-4 3 5",
  Circle: "M12 4a8 8 0 1 0 0.01 0",
  "Figure eight": "M12 12c-3-4-8-4-8 0s5 4 8 0 8-4 8 0-5 4-8 0z",
  Line: "M4 12h16M7 9l-3 3 3 3M17 9l3 3-3 3",
  Strobe: "M13 2L4 14h7l-1 8 9-12h-7z",
  Flicker: "M12 3c3 4 5 6 5 10a5 5 0 0 1-10 0c0-2 1-3 2-4 0 2 1 3 2 3 0-3-1-5 1-9z",
  Noise: "M3 12h2l1-5 2 10 2-7 2 4 2-6 2 8 2-4h3",
  Smooth: "M3 18c6 0 6-12 18-12",
  Limit: "M3 18l8-10h10M3 6h18",
  Curve: "M3 20c8 0 10-16 18-16",
  Expression:
    "M9 4c-3 0-3 3-3 5s-1 3-3 3c2 0 3 1 3 3s0 5 3 5M15 4c3 0 3 3 3 5s1 3 3 3c-2 0-3 1-3 3s0 5-3 5",
};

/** The browser label of a device (its kind in words). */
export function browserLabel(device: Device): string {
  switch (device.kind.type) {
    case "Animation":
      if (device.kind.steps > 0) return "Steps";
      return (
        { Sine: "Sine", Sawtooth: "Saw", Triangle: "Triangle", Square: "Square", Random: "Random" }[
          device.kind.shape
        ] ?? "Sine"
      );
    case "Movement":
      return (
        { Circle: "Circle", FigureEight: "Figure eight", Line: "Line" }[device.kind.figure] ??
        "Circle"
      );
    case "Effect":
      return device.kind.effect;
    case "Expression":
      return "Expression";
  }
}

export function deviceIcon(device: Device): string {
  return BROWSER_ICONS[browserLabel(device)] ?? BROWSER_ICONS["Sine"] ?? "";
}

export function deviceColour(device: Device): string {
  return KIND_COLOURS[kindLabel(device)];
}

/** The value of a parameter in words: "2 beats", "10 %", "3 × per beat". */
// @req FR-473
export function paramText(device: Device, control: ParamControl, value: number): string {
  if (control.param === "Speed") return speedLabel(device.speed);
  const rounded = Math.round(value * 100) / 100;
  return control.unit ? `${rounded} ${control.unit}` : `${rounded} × per beat`;
}

/** A parameter of a device that the picker can tick. */
export interface PickParam {
  key: string;
  device: number;
  param: Param;
  label: string;
  meta: string;
  min: number;
  max: number;
}

/** A device of the picker with its parameters. */
export interface PickDevice {
  id: number;
  name: string;
  kind: string;
  colour: string;
  params: PickParam[];
}

/** The key of a parameter in the picker. */
export const paramKey = (device: number, param: Param | string) => `${device}:${param}`;

/**
 * The parameters the picker offers: those of every device of the chain with
 * any, except `skip` (the animation that does the mapping; FR-483, FR-485).
 */
// @req FR-483, FR-485
export function pickDevices(chain: Chain, skip: number | null): PickDevice[] {
  return chain.devices
    .filter((d) => d.id !== skip)
    .map((d) => ({
      id: d.id,
      name: d.name,
      kind: kindLabel(d) + (d.on ? "" : " · off"),
      colour: deviceColour(d),
      params: parameters(d)
        .filter((p) => !p.more && p.param !== "FadeIn" && p.param !== "FadeOut")
        .map((p) => {
          const param = p.param as Param;
          return {
            key: paramKey(d.id, param),
            device: d.id,
            param,
            label: p.label,
            meta:
              p.param === "Speed"
                ? speedLabel(d.speed)
                : `${paramValue(d, p.param)} ${p.unit}`.trim(),
            min: p.min,
            max: p.max,
          };
        }),
    }))
    .filter((d) => d.params.length > 0);
}

/** The text above a result line: `now` in percent. */
export const LINE_COLOURS = ["#f5a524", "#8ab8ff", "#7fd8a8", "#ff7a90"];
