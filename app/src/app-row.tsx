import { useEffect, useState } from 'react';
import { type App, getIcon } from './commands';

type Props = { app: App; onChange: (blocked: boolean, mic: boolean) => Promise<void> };

export const isBlockWanted = (app: App) =>
  !['notBlocked', 'waitingToUnblock'].includes(app.state.type);

export function AppRow({ app, onChange }: Props) {
  // What was just clicked, shown until the change has been made.
  const [pending, setPending] = useState<{ blocked: boolean; mic: boolean }>();
  const wanted = isBlockWanted(app);
  const { blocked, mic } = pending ?? { blocked: wanted, mic: wanted && app.mic };
  const { text, tone } = describe(app);

  const change = async (blocked: boolean, mic: boolean) => {
    setPending({ blocked, mic });
    await onChange(blocked, mic);
    setPending(undefined);
  };

  return (
    <li>
      <label className="row" title={app.exe}>
        <Icon exe={app.exe} />
        <span className="details">
          <span className="name">{app.name}</span>
          <small className={tone}>{text}</small>
        </span>
        <input
          type="checkbox"
          role="switch"
          aria-label={`Block voice chat in ${app.name}`}
          checked={blocked}
          disabled={pending !== undefined}
          onChange={(event) => change(event.target.checked, false)}
        />
      </label>
      {blocked && (
        <label className="option">
          <input
            type="checkbox"
            checked={mic}
            disabled={pending !== undefined}
            onChange={(event) => change(true, event.target.checked)}
          />
          Block its mic too, so nobody hears you
        </label>
      )}
    </li>
  );
}

function Icon({ exe }: { exe: string }) {
  const [url, setUrl] = useState<string | null>(null);

  useEffect(() => {
    let current = true;
    getIcon(exe).then(
      (icon) => current && setUrl(icon),
      () => {},
    );
    return () => {
      current = false;
    };
  }, [exe]);

  return url ? <img className="icon" src={url} alt="" /> : <span className="icon" />;
}

function describe(app: App): { text: string; tone?: 'success' | 'warning' | 'danger' } {
  switch (app.state.type) {
    case 'blocked':
      return { text: 'Voice chat blocked', tone: 'success' };
    case 'waitingToBlock':
      return { text: 'Will be blocked when it next uses audio', tone: 'warning' };
    case 'waitingToUnblock':
      return { text: 'Will be unblocked when it next uses audio', tone: 'warning' };
    case 'failed':
      return { text: `Couldn’t change: ${app.state.error}`, tone: 'danger' };
    case 'notBlocked':
      if (app.usingAudio) return { text: 'Open now' };
      return { text: app.lastUsedMic ? `Used the mic ${ago(app.lastUsedMic)}` : 'Not running' };
  }
}

const relative = new Intl.RelativeTimeFormat('en', { numeric: 'auto' });

function ago(time: number) {
  const minutes = Math.round((time - Date.now()) / 60_000);
  if (minutes > -1) return 'just now';
  if (minutes > -60) return relative.format(minutes, 'minute');
  if (minutes > -60 * 24) return relative.format(Math.round(minutes / 60), 'hour');
  return relative.format(Math.round(minutes / 60 / 24), 'day');
}
