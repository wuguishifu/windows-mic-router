import { useEffect, useState } from 'react';
import { getUpdateStatus, onUpdateChanged, type UpdateStatus } from './commands';

/** How updating is going, kept up to date. */
export function useUpdateStatus() {
  const [status, setStatus] = useState<UpdateStatus>();

  useEffect(() => {
    // Read once it's listening, so a change in between isn't missed.
    return onUpdateChanged(setStatus, () => void getUpdateStatus().then(setStatus));
  }, []);

  return status;
}
