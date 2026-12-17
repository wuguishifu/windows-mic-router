import { useEffect, useState } from 'react';
import { getStartWithWindows, setStartWithWindows } from './commands';

export function App() {
  const [error, setError] = useState<string>();

  return (
    <main>
      <header>
        <h1>Mic Router</h1>
        <p>Stops apps&rsquo; voice chat from putting Bluetooth headphones in hands-free mode.</p>
      </header>
      {error && (
        <p className="error" role="alert">
          {error}
        </p>
      )}
      <StartWithWindows onError={setError} />
    </main>
  );
}

function StartWithWindows({ onError }: { onError: (error: string | undefined) => void }) {
  const [enabled, setEnabled] = useState<boolean>();

  useEffect(() => {
    getStartWithWindows().then(setEnabled, (error) => onError(String(error)));
  }, [onError]);

  const change = async (next: boolean) => {
    setEnabled(next);
    try {
      await setStartWithWindows(next);
      onError(undefined);
    } catch (error) {
      setEnabled(!next);
      onError(String(error));
    }
  };

  return (
    <label className="setting">
      <span>
        Start with Windows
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
