import { useEffect, useState } from 'react';
import { AppRow } from './app-row';
import { chooseApp, getStartWithWindows, setBlocked, setStartWithWindows } from './commands';
import { useApps } from './use-apps';

export function App() {
  const { list, refresh } = useApps();
  const [error, setError] = useState<string>();

  const block = async (exe: string, blocked: boolean) => {
    try {
      await setBlocked(exe, blocked);
      setError(undefined);
    } catch (error) {
      setError(String(error));
    }
    await refresh();
  };

  const browse = async () => {
    const exe = await chooseApp();
    if (exe) await block(exe, true);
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
              <AppRow key={app.exe} app={app} onChange={(blocked) => block(app.exe, blocked)} />
            ))}
          </ul>
        )}
      </section>
      <StartWithWindows onError={setError} />
    </main>
  );
}

function StartWithWindows({ onError }: { onError: (error: string | undefined) => void }) {
  // Undefined while it's being read or changed.
  const [enabled, setEnabled] = useState<boolean>();

  useEffect(() => {
    getStartWithWindows().then(setEnabled, (error) => onError(String(error)));
  }, [onError]);

  const change = async (next: boolean) => {
    setEnabled(undefined);
    try {
      await setStartWithWindows(next);
      onError(undefined);
    } catch (error) {
      onError(String(error));
    }
    // Read back, so it shows what Windows has even if the change failed.
    await getStartWithWindows().then(setEnabled, (error) => onError(String(error)));
  };

  return (
    <label className="row setting">
      <span className="details">
        <span className="name">Start with Windows</span>
        <small>Runs in the tray, and keeps apps blocked as they update.</small>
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
