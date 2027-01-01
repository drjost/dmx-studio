// What every screen of the shell gets (ADR-0063). One object, so that a new
// screen needs no change in the shell.
import type { ChannelsReport } from "../protocol/ChannelsReport";
import type { ClientMessage } from "../protocol/ClientMessage";
import type { EffectPreviewReport } from "../protocol/EffectPreviewReport";
import type { FixtureType } from "../protocol/FixtureType";
import type { FlowReport } from "../protocol/FlowReport";
import type { Found } from "../protocol/Found";
import type { NetworkStatus } from "../protocol/NetworkStatus";
import type { DeviceTraffic } from "../protocol/DeviceTraffic";
import type { NodeList } from "../protocol/NodeList";
import type { State } from "../protocol/State";
import type { ProjectList } from "../lib/connection";
import type { MasterStatus } from "../lib/master";
import type { MidiRouter } from "../lib/midi";
import type { View } from "../lib/shell";

/** Opens a view from a control of a page, e.g. a fixture in Signal flow (FR-910). */
export type OpenView = (view: View, section?: string) => void;
/** The context key under which Live offers its {@link OpenView}. */
export const OPEN_VIEW = "dmx-studio.open-view";

/** The layout of the window itself, also where a screen is drawn wide on a phone (FR-500). */
export type WindowLayout = () => "phone" | "wide";
/** The context key under which the shell offers its {@link WindowLayout}. */
export const WINDOW_LAYOUT = "dmx-studio.window-layout";

export interface ScreenContext {
  show: State;
  send: (message: ClientMessage) => void;
  /** The layout the screen is drawn in; screens opened from More are drawn wide. */
  layout: "phone" | "wide";
  width: number;
  height: number;
  /** How side panels open (FR-502). */
  panels: "sheet" | "drawer" | "side";
  /** Live tells the shell when to move the masters to the top bar (FR-1621). */
  onLiveEdit?: (editing: boolean) => void;
  /** The fixtures selected for setting by hand, shared by Live and Channels. */
  selection: number[];
  select: (ids: number[]) => void;
  projects: ProjectList | undefined;
  /** The last answers of the fixture library (ADR-0045). */
  library: { found: Found | undefined; manufacturers: string[]; opened: FixtureType | undefined };
  /** A part of the screen to show first, e.g. "Output" in Settings. */
  section: string | undefined;
  /** Rises with each navigation, also to the section chosen last (FR-526). */
  navigation?: number;
  /** Marks a linked section as used when the operator chooses another sub-view. */
  consumeSection?: () => void;
  /** Opens another view, e.g. Settings from a button on a screen. */
  open: (view: View, section?: string) => void;
  /** The master role of this device and the one before it (US-031). */
  master: { status: MasterStatus | undefined; previous: MasterStatus | null };
  /** The last Signal flow report for what this device watches (ADR-0060). */
  flow: FlowReport | undefined;
  /** The last live values of the universe this device watches (ADR-0072). */
  channels: ChannelsReport | undefined;
  /** The last frame of the effect test run this device watches (FR-999). */
  effectPreview: EffectPreviewReport | undefined;
  /** The last rename or deletion of a watched definition (FR-999). */
  effectMoved?: { from: string; to: string | null };
  /** The definitions of the shared effect library (FR-821). */
  effectLibrary?: string[];
  /** Latest server refusal; the protocol does not identify its request. */
  lastError?: { message: string; at: number };
  /** The node list of the server (ADR-0031). */
  nodes: NodeList | undefined;
  /** What the server sends to each device (FR-1507). */
  traffic?: DeviceTraffic[];
  /**
   * The network settings, when they came, and whether this device could not
   * reach the new web port (FR-045, FR-046).
   */
  network: { status: NetworkStatus | undefined; at: number; unreachable: boolean };
  /** Whether the connection to the server is up. */
  connected: boolean;
  /** The MIDI controllers of this device (ADR-0078); `version` changes with their news. */
  midi?: { router: MidiRouter; version: number };
}
