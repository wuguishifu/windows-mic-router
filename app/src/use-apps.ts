import { useCallback, useEffect, useRef, useState } from 'react';
import { type App, type AppList, getApps, onAppsChanged } from './commands';

/**
 * The apps to choose from, kept up to date. They stay in the order they were first shown in, so
 * rows don't move while they're being clicked.
 */
export function useApps() {
  const [list, setList] = useState<AppList>();
  const order = useRef<string[]>([]);
  const latestRequest = useRef(0);

  const refresh = useCallback(async () => {
    const request = ++latestRequest.current;
    let next: AppList;
    try {
      next = await getApps();
    } catch (error) {
      next = { apps: [], error: String(error) };
    }
    // A slower, older answer mustn't replace a newer one.
    if (request !== latestRequest.current) return;
    for (const { exe } of next.apps) {
      if (!order.current.includes(exe)) order.current.push(exe);
    }
    const position = (app: App) => order.current.indexOf(app.exe);
    setList({ ...next, apps: next.apps.toSorted((a, b) => position(a) - position(b)) });
  }, []);

  useEffect(() => {
    const stop = onAppsChanged(refresh);
    void refresh();
    return stop;
  }, [refresh]);

  return { list, refresh };
}
