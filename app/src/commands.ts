import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

// Mirrors app/src-tauri/src/apps.rs.
export type App = {
  exe: string;
  name: string;
  state: AppState;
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

export const getApps = () => invoke<AppList>('get_apps');
export const setBlocked = (exe: string, blocked: boolean) =>
  invoke<void>('set_blocked', { exe, blocked });
/** Asks the user for an exe. `null` if they cancel. */
export const chooseApp = () => invoke<string | null>('choose_app');
/** An exe's icon as a data URL, if it has one. */
export const getIcon = (exe: string) => invoke<string | null>('get_icon', { exe });
/** Calls back when `getApps` may have changed, until the returned function is called. */
export const onAppsChanged = (callback: () => void) => {
  const unlisten = listen('apps-changed', callback);
  return () => void unlisten.then((stop) => stop());
};

/** Whether Windows starts the app, in the tray, at sign-in. */
export const getStartWithWindows = () => invoke<boolean>('get_start_with_windows');
export const setStartWithWindows = (enabled: boolean) =>
  invoke<void>('set_start_with_windows', { enabled });
