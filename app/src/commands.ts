import { invoke } from '@tauri-apps/api/core';

/** Whether Windows starts the app, in the tray, at sign-in. */
export const getStartWithWindows = () => invoke<boolean>('get_start_with_windows');
export const setStartWithWindows = (enabled: boolean) =>
  invoke<void>('set_start_with_windows', { enabled });
