// The screens of the phone layout (board Phone): the tabs Live, Channels and
// Setup and some views of More have a layout of their own; every other view is
// drawn wide (FR-511).
import type { Component } from "svelte";
import type { View } from "../lib/shell";
import type { ScreenContext } from "../screens/context";
import "./phone.css";
import PhoneChannels from "./PhoneChannels.svelte";
import PhoneEffects from "./PhoneEffects.svelte";
import PhoneLive from "./PhoneLive.svelte";
import PhoneProjects from "./PhoneProjects.svelte";
import PhoneSettings from "./PhoneSettings.svelte";
import PhoneSetup from "./PhoneSetup.svelte";

export const PHONE_SCREENS: Partial<Record<View, Component<{ ctx: ScreenContext }>>> = {
  Live: PhoneLive,
  Channels: PhoneChannels,
  Setup: PhoneSetup,
  Effects: PhoneEffects,
  Projects: PhoneProjects,
  Settings: PhoneSettings,
};
