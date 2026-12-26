// The one place where screens are registered (ADR-0063). A later step adds
// its screen here and its name in `lib/shell.ts`; the shell in `App.svelte`
// draws whatever this table names.
import type { Component } from "svelte";
import type { View } from "../lib/shell";
import type { ScreenContext } from "./context";
import AnimationsScreen from "./AnimationsScreen.svelte";
import ChannelsScreen from "./ChannelsScreen.svelte";
import ConnectionsScreen from "./ConnectionsScreen.svelte";
import EffectsScreen from "./EffectsScreen.svelte";
import LiveScreen from "./LiveScreen.svelte";
import ProjectsScreen from "./ProjectsScreen.svelte";
import SettingsScreen from "./SettingsScreen.svelte";
import SetupScreen from "./SetupScreen.svelte";
import SignalFlowScreen from "./SignalFlowScreen.svelte";

export const SCREENS: Record<View, Component<{ ctx: ScreenContext }>> = {
  Setup: SetupScreen,
  Live: LiveScreen,
  Channels: ChannelsScreen,
  "Signal flow": SignalFlowScreen,
  Effects: EffectsScreen,
  Animations: AnimationsScreen,
  Settings: SettingsScreen,
  Projects: ProjectsScreen,
  Connections: ConnectionsScreen,
};
