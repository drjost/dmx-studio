// The fader behaviour Channel value (FR-721 to FR-723): a remote of one group
// channel or DMX channel. The server keeps one value per channel.
import type { ChannelValue } from "../protocol/ChannelValue";
import type { Control } from "../protocol/Control";
import type { FlowChannel } from "../protocol/FlowChannel";
import type { Link } from "../protocol/Link";
import type { State } from "../protocol/State";
import { COLOUR_PARTS, colourLinks } from "./groupcolour";
import { targetsOf } from "./pages";
import { drivenByRows, rowBehaviour } from "./rows";

/** The name of the source of every channel value in the mix. */
export const CHANNEL_VALUE = "Channel value";

/** The one group channel or DMX channel a control is linked to, if it is. */
export function channelLink(control: Control): Link | undefined {
  const [first, ...more] = targetsOf(control);
  if (more.length > 0) return undefined;
  return first?.type === "GroupChannel" || first?.type === "Channel" ? first : undefined;
}

function same(a: Link, b: Link): boolean {
  if (a.type === "GroupChannel" && b.type === "GroupChannel") {
    return a.group === b.group && a.channel === b.channel;
  }
  return (
    a.type === "Channel" &&
    b.type === "Channel" &&
    a.universe === b.universe &&
    a.channel === b.channel
  );
}

/** Whether a control is a fader with the behaviour Channel value. */
export function isChannelFader(control: Control): boolean {
  const chosen = drivenByRows(control) ? rowBehaviour(control) : control.behaviour;
  return control.kind === "Fader" && chosen === "ChannelValue" && !!channelLink(control);
}

/**
 * Whether a control sets channel values: a fader with that behaviour, or a
 * colour picker on the colour of a group (FR-726).
 */
export function isChannelRemote(control: Control): boolean {
  return isChannelFader(control) || colourLinks(control).length > 0;
}

/** The value the server holds for the channel of a control, if any. */
export function channelValue(control: Control, show: State): ChannelValue | undefined {
  const link = channelLink(control);
  return link && show.channel_values?.find((v) => same(v.target, link));
}

/** The output of the channel of a fader while another source wins (FR-722). */
// @req FR-722
export function channelMark(control: Control, show: State): number | undefined {
  return isChannelFader(control) ? channelValue(control, show)?.output : undefined;
}

/** Every control that sets channel values, a linked one once. */
export function channelFaders(show: State): Control[] {
  const seen = new Set<string>();
  return show.layouts
    .flatMap((l) => l.pages)
    .flatMap((p) => p.controls)
    .filter((c) => isChannelRemote(c) && !seen.has(c.name) && seen.add(c.name));
}

/** "Channel value (A, B)" for the faders given. */
export function channelInputName(faders: Control[]): string {
  const names = faders.map((c) => c.label?.trim() || c.name);
  return names.length > 0 ? `${CHANNEL_VALUE} (${names.join(", ")})` : CHANNEL_VALUE;
}

/**
 * The name of a source of a fixture channel in Signal flow: the input
 * "Channel value" names the faders of that channel (FR-723).
 */
// @req FR-723
export function channelSourceName(
  show: State,
  channel: FlowChannel,
  source: { name: string; group: string | null; channel: string | null },
): string {
  if (source.name !== CHANNEL_VALUE) return source.name;
  return channelInputName(channelFaders(show).filter((c) => feedsChannel(c, channel, source)));
}

/** Whether a channel value control is the one behind a "Channel value" source. */
export function feedsChannel(
  control: Control,
  channel: FlowChannel,
  source: { group: string | null; channel: string | null },
): boolean {
  // @req FR-726
  if (colourLinks(control).some((g) => g === source.group)) {
    return COLOUR_PARTS.some(([part]) => part === source.channel);
  }
  const link = channelLink(control);
  if (link?.type === "GroupChannel") {
    return link.group === source.group && link.channel === source.channel;
  }
  return (
    link?.type === "Channel" &&
    !source.group &&
    link.universe === channel.universe &&
    channel.addresses.includes(link.channel)
  );
}
