import { checkForUpdates, installUpdate, setPrereleases, type UpdateStatus } from './commands';

/** Offers an update that's ready, at the top of the window. */
export function UpdateBanner({ status }: { status: UpdateStatus }) {
  if (status.progress.type !== 'ready') return null;
  return (
    <div className="banner">
      <span className="details">
        <span className="name">Version {status.progress.version} is ready</span>
        <small>Installs when Mic Router next starts, or now if you like.</small>
      </span>
      <button type="button" onClick={installUpdate}>
        Install
      </button>
    </div>
  );
}

type Props = {
  status: UpdateStatus;
  /** Makes a change, and shows its error if it fails. */
  onChange: (change: () => Promise<void>) => Promise<void>;
};

export function UpdateSettings({ status, onChange }: Props) {
  const { currentVersion, prereleases, progress } = status;
  const isBusy = progress.type === 'checking' || progress.type === 'downloading';

  return (
    <>
      <div className="row">
        <span className="details">
          <span className="name">Version {currentVersion}</span>
          <small className={progress.type === 'failed' ? 'danger' : undefined}>
            {describe(status)}
          </small>
        </span>
        {progress.type === 'ready' ? (
          <button type="button" onClick={installUpdate}>
            Install
          </button>
        ) : (
          progress.type !== 'off' && (
            <button type="button" disabled={isBusy} onClick={checkForUpdates}>
              Check now
            </button>
          )
        )}
      </div>
      {progress.type !== 'off' && (
        <label className="row">
          <span className="details">
            <span className="name">Get prereleases</span>
            <small>Updates to every change as it&rsquo;s made. They&rsquo;re less tested.</small>
          </span>
          <input
            type="checkbox"
            role="switch"
            checked={prereleases}
            onChange={(event) => {
              const next = event.target.checked;
              void onChange(() => setPrereleases(next));
            }}
          />
        </label>
      )}
    </>
  );
}

function describe({ progress }: UpdateStatus) {
  switch (progress.type) {
    case 'off':
      return 'This build doesn’t update itself.';
    case 'notChecked':
      return 'Hasn’t checked for updates yet.';
    case 'checking':
      return 'Checking for updates…';
    case 'upToDate':
      return 'Up to date.';
    case 'downloading':
      return `Downloading version ${progress.version}… ${
        progress.percent === null ? '' : `${progress.percent}%`
      }`;
    case 'ready':
      return `Version ${progress.version} is ready to install.`;
    case 'failed':
      return progress.error;
  }
}
