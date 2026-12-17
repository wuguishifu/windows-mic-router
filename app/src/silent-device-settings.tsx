import { useCallback, useEffect, useState } from 'react';
import {
  type DeviceChoice,
  getSilentDevices,
  onAppsChanged,
  type SilentDevice,
  type SilentDevices,
  setSilentDevice,
} from './commands';

type Props = {
  /** Makes a change, and shows its error if it fails. */
  onChange: (change: () => Promise<void>) => Promise<void>;
};

/** Where blocked audio goes. */
export function SilentDeviceSettings({ onChange }: Props) {
  const [devices, setDevices] = useState<SilentDevices>();
  const [error, setError] = useState<string>();

  const refresh = useCallback(async () => {
    try {
      setDevices(await getSilentDevices());
      setError(undefined);
    } catch (error) {
      setError(String(error));
    }
  }, []);

  useEffect(() => {
    const stop = onAppsChanged(refresh);
    void refresh();
    return stop;
  }, [refresh]);

  const choose = async (flow: keyof SilentDevices, device: SilentDevice | null) => {
    await onChange(() => setSilentDevice(flow, device));
    await refresh();
  };

  if (!devices) return error ? <p className="row danger">{error}</p> : null;
  return (
    <>
      <DevicePicker
        name="Send blocked voice chat to"
        hint="Pick a device you don’t listen to."
        choice={devices.playback}
        onChoose={(device) => choose('playback', device)}
      />
      <DevicePicker
        name="Use as a blocked app’s mic"
        hint="Pick a device that doesn’t pick anything up."
        choice={devices.recording}
        onChoose={(device) => choose('recording', device)}
      />
    </>
  );
}

type PickerProps = {
  name: string;
  hint: string;
  choice: DeviceChoice;
  onChoose: (device: SilentDevice | null) => void;
};

function DevicePicker({ name, hint, choice, onChoose }: PickerProps) {
  const { chosen, error, options } = choice;
  const isMissing = chosen && !options.some((device) => device.id === chosen.id);

  return (
    <label className="row">
      <span className="details">
        <span className="name">{name}</span>
        {error ? <small className="danger">{error}</small> : <small>{hint}</small>}
      </span>
      <select
        value={chosen?.id ?? ''}
        onChange={(event) =>
          onChoose(options.find((device) => device.id === event.target.value) ?? null)
        }
      >
        <option value="">Steam’s silent device</option>
        {isMissing && <option value={chosen.id}>{chosen.name} (missing)</option>}
        {options.map((device) => (
          <option key={device.id} value={device.id}>
            {device.name}
          </option>
        ))}
      </select>
    </label>
  );
}
