import { useEffect, useState } from 'react';
import { AppRow, isBlockWanted } from './app-row';
import {
  chooseApp,
  getStartWithWindows,
  setBlocked,
  setStartWithWindows,
  unblockAll,
} from './commands';
import { SilentDeviceSettings } from './silent-device-settings';
import { UpdateBanner, UpdateSettings } from './update-settings';
import { useApps } from './use-apps';
import { useUpdateStatus } from './use-update-status';

export function App() {
  const { list, refresh } = useApps();
  const updateStatus = useUpdateStatus();
  const [error, setError] = useState<string>();

  const update = async (change: () => Promise<void>) => {
    try {
      await change();
      setError(undefined);
    } catch (error) {
      setError(String(error));
    }
    await refresh();
  };

  const browse = async () => {
    const exe = await chooseApp();
    if (exe) await update(() => setBlocked(exe, true, false));
  };

  const shownError = error ?? list?.error;

  return (
    <main>
      <header>
        <h1>Mic Router</h1>
        <p>
          Turn on an app to block its voice chat, so it can&rsquo;t put your Bluetooth headphones
          in hands-free mode. You won&rsquo;t hear other people in it, but its other sound
          isn&rsquo;t affected.
        </p>
      </header>
      {updateStatus && <UpdateBanner status={updateStatus} />}
      {shownError && (
        <p className="error" role="alert">
          {shownError}
        </p>
      )}
      <section aria-labelledby="apps">
        <div className="heading">
          <h2 id="apps">Apps</h2>
          <button type="button" onClick={browse}>
            Browse&hellip;
          </button>
        </div>
        {list && list.apps.length === 0 ? (
          <p className="empty">Apps show up here once they use audio or the microphone.</p>
        ) : (
          <ul>
            {list?.apps.map((app) => (
              <AppRow
                key={app.exe}
                app={app}
                onChange={(blocked, mic) => update(() => setBlocked(app.exe, blocked, mic))}
              />
            ))}
          </ul>
        )}
      </section>
      <section aria-labelledby="settings">
        <div className="heading">
          <h2 id="settings">Settings</h2>
        </div>
        <div className="settings">
          <StartWithWindows />
          <SilentDeviceSettings onChange={update} />
          <div className="row">
            <span className="details">
              <span className="name">Unblock all apps</span>
              <small>Apps that are closed are unblocked when they next use audio.</small>
            </span>
            <button
              type="button"
              disabled={!list?.apps.some((app) => isBlockWanted(app))}
              onClick={() => update(unblockAll)}
            >
              Unblock all
            </button>
          </div>
          {updateStatus && <UpdateSettings status={updateStatus} onChange={update} />}
        </div>
      </section>
    </main>
  );
}

function StartWithWindows() {
  // Undefined while it's being read or changed.
  const [enabled, setEnabled] = useState<boolean>();
  const [error, setError] = useState<string>();

  useEffect(() => {
    getStartWithWindows().then(setEnabled, (error) => setError(String(error)));
  }, []);

  const change = async (next: boolean) => {
    setEnabled(undefined);
    try {
      await setStartWithWindows(next);
      setError(undefined);
    } catch (error) {
      setError(String(error));
    }
    // Read back, so it shows what Windows has even if the change failed.
    setEnabled(await getStartWithWindows().catch(() => !next));
  };

  return (
    <label className="row">
      <span className="details">
        <span className="name">Start with Windows</span>
        {error ? (
          <small className="danger">{error}</small>
        ) : (
          <small>Runs in the tray, and keeps apps blocked as they update.</small>
        )}
      </span>
      <input
        type="checkbox"
        role="switch"
        checked={enabled ?? false}
        disabled={enabled === undefined}
        onChange={(event) => change(event.target.checked)}
      />
    </label>
  );
}
