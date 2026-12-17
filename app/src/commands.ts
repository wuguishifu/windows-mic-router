import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

// Mirrors app/src-tauri/src/apps.rs.
export type App = {
  exe: string;
  name: string;
  state: AppState;
  /** Whether its mic is blocked too. */
  mic: boolean;
  usingAudio: boolean;
  /** When it last started using the microphone, in milliseconds since 1970. */
  lastUsedMic: number | null;
};

export type AppState =
  | { type: 'notBlocked' }
  | { type: 'blocked' }
  | { type: 'waitingToBlock' }
  | { type: 'waitingToUnblock' }
  | { type: 'failed'; error: string };

// Mirrors app/src-tauri/src/blocking.rs.
export type AppList = {
  apps: App[];
  /** Why blocks couldn't be applied, if they couldn't. */
  error: string | null;
};

/** Where blocked audio goes. */
export type SilentDevices = { playback: DeviceChoice; recording: DeviceChoice };

export type DeviceChoice = {
  /** `null` for Steam's device. */
  chosen: SilentDevice | null;
  /** Why audio can't be sent there, if it can't. */
  error: string | null;
  options: SilentDevice[];
};

export type SilentDevice = { id: string; name: string };

export const getApps = () => invoke<AppList>('get_apps');
export const setBlocked = (exe: string, blocked: boolean, mic: boolean) =>
  invoke<void>('set_blocked', { exe, blocked, mic });
export const unblockAll = () => invoke<void>('unblock_all');
export const getSilentDevices = () => invoke<SilentDevices>('get_silent_devices');
/** `null` goes back to Steam's device. */
export const setSilentDevice = (flow: keyof SilentDevices, device: SilentDevice | null) =>
  invoke<void>('set_silent_device', { flow, device });
/** Asks the user for an exe. `null` if they cancel. */
export const chooseApp = () => invoke<string | null>('choose_app');
/** An exe's icon as a data URL, if it has one. */
export const getIcon = (exe: string) => invoke<string | null>('get_icon', { exe });
/** Calls back when `getApps` or `getSilentDevices` may have changed, until the returned function is called. */
export const onAppsChanged = (callback: () => void) => {
  const unlisten = listen('apps-changed', callback);
  return () => void unlisten.then((stop) => stop());
};

/** Whether Windows starts the app, in the tray, at sign-in. */
export const getStartWithWindows = () => invoke<boolean>('get_start_with_windows');
export const setStartWithWindows = (enabled: boolean) =>
  invoke<void>('set_start_with_windows', { enabled });

// Mirrors app/src-tauri/src/updates.rs.
export type UpdateStatus = {
  currentVersion: string;
  prereleases: boolean;
  progress: UpdateProgress;
};

export type UpdateProgress =
  | { type: 'off' }
  | { type: 'notChecked' }
  | { type: 'checking' }
  | { type: 'upToDate' }
  | { type: 'downloading'; version: string; percent: number | null }
  | { type: 'ready'; version: string }
  | { type: 'failed'; error: string };

export const getUpdateStatus = () => invoke<UpdateStatus>('get_update_status');
export const checkForUpdates = () => invoke<void>('check_for_updates');
export const setPrereleases = (prereleases: boolean) =>
  invoke<void>('set_prereleases', { prereleases });
/** Closes the app if it works. The status has the error if not. */
export const installUpdate = () => invoke<void>('install_update');
/** Calls back with each change once it's listening, until the returned function is called. */
export const onUpdateChanged = (
  callback: (status: UpdateStatus) => void,
  onListening: () => void,
) => {
  const unlisten = listen<UpdateStatus>('update-changed', ({ payload }) => callback(payload));
  void unlisten.then(onListening);
  return () => void unlisten.then((stop) => stop());
};
