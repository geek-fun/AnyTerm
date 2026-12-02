type Fixture = {
  calls: string[];
  updateChecks: boolean[];
  setUpdate: (_update: { rid: number; version: string; notes: string } | null) => void;
  defer: (_command: string) => void;
  settle: (_command: string, _failure?: string) => void;
};

declare global {
  interface Window {
    anytermFixture: Fixture;
  }
}

export const installDesktopFixture = ({ failInitialHostLoad = false }) => {
  const hosts = new Map<string, unknown>([
    [
      'host-1',
      {
        id: 'host-1',
        name: 'Example host',
        host: 'ssh.example.test',
        port: 22,
        username: '',
        secretId: 'key-1',
      },
    ],
  ]);
  const keychains = new Map<string, unknown>([
    [
      'key-1',
      {
        id: 'key-1',
        name: 'Example keychain',
        type: 'PASSWORD',
        username: 'example',
        password: 'fixture-only',
      },
    ],
  ]);
  const calls: string[] = [];
  const updateChecks: boolean[] = [];
  let update: { rid: number; version: string; notes: string } | null = null;
  let nextCallback = 0;
  const deferred = new Map<string, Promise<void>>();
  const settlers = new Map<string, (_failure?: string) => void>();
  let failHostLoad = failInitialHostLoad;

  window.anytermFixture = {
    calls,
    updateChecks,
    setUpdate: value => {
      update = value;
    },
    defer: command => {
      deferred.set(
        command,
        new Promise((resolve, reject) => {
          settlers.set(command, failure => (failure ? reject(new Error(failure)) : resolve()));
        }),
      );
    },
    settle: (command, failure) => {
      settlers.get(command)?.(failure);
      settlers.delete(command);
    },
  };

  Object.assign(window, {
    isTauri: true,
    __TAURI_INTERNALS__: {
      transformCallback: () => ++nextCallback,
      invoke: async (
        command: string,
        args: { path?: string; rid?: number; key?: string; value?: unknown; diagnostics?: boolean },
      ) => {
        calls.push(command);
        const pending = deferred.get(command);
        deferred.delete(command);
        if (pending) await pending;

        const store = args?.rid === 1 ? hosts : keychains;
        switch (command) {
          case 'plugin:store|load':
            return args.path?.includes('connections') ? 1 : 2;
          case 'plugin:store|values':
            if (args.rid === 1 && failHostLoad) {
              failHostLoad = false;
              throw new Error('Fixture could not load hosts');
            }
            return Array.from(store.values());
          case 'plugin:store|set':
            if (args.key && args.value) store.set(args.key, args.value);
            return;
          case 'plugin:store|delete':
            if (args.key) store.delete(args.key);
            return;
          case 'plugin:store|save':
          case 'ssh_test_connection':
            return;
          case 'check_app_update':
            updateChecks.push(args.diagnostics === true);
            return update;
          case 'install_app_update':
          case 'plugin:resources|close':
          case 'plugin:process|restart':
            return;
          case 'plugin:app|version':
            return '0.0.0-test';
          default:
            throw new Error(`Unexpected Tauri command: ${command}`);
        }
      },
    },
  });
};
