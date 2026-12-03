type Fixture = {
  calls: string[];
  updateChecks: boolean[];
  setUpdate: (_update: { rid: number; version: string; notes: string } | null) => void;
  arguments: [string, unknown][];
  defer: (_command: string) => void;
  settle: (_command: string, _failure?: string) => void;
  requestCommand: () => void;
  lockVault: () => void;
};

declare global {
  interface Window {
    anytermFixture: Fixture;
  }
}

export const installDesktopFixture = ({
  failInitialHostLoad = false,
  assistant = false,
  hardenedVault = false,
  ultimate = true,
}) => {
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
        secretRef: { id: 'vault-password-1', kind: 'PASSWORD', createdAt: 1 },
      },
    ],
  ]);
  const calls: string[] = [];
  const updateChecks: boolean[] = [];
  let update: { rid: number; version: string; notes: string } | null = null;
  const argumentsList: [string, unknown][] = [];
  const deferred = new Map<string, Promise<void>>();
  const settlers = new Map<string, (_failure?: string) => void>();
  const callbacks = new Map<number, (_payload: unknown) => void>();
  const listeners = new Map<string, Set<number>>();
  let callbackId = 0;
  let failHostLoad = failInitialHostLoad;
  let hasUltimate = ultimate;
  let signingIn = false;
  let usedTokens = 30;
  let vault = {
    mode: hardenedVault ? 'hardened' : 'standard',
    locked: hardenedVault,
    keychainCleanupPending: false,
  };
  const announceVault = () => {
    listeners
      .get('credential-vault-status')
      ?.forEach(id => callbacks.get(id)?.({ payload: vault }));
  };
  let access = { enabled: false, hosts: {} };
  let revision = 0;
  let requests: unknown[] = [];
  const audit: unknown[] = [];
  const announceMcp = () => {
    revision++;
    listeners.get('mcp-state-changed')?.forEach(id => callbacks.get(id)?.({ payload: null }));
  };
  const mcpStatus = () => ({
    revision,
    access,
    port: access.enabled ? 9122 : null,
    shared: [],
    requests,
  });

  window.anytermFixture = {
    calls,
    updateChecks,
    setUpdate: value => {
      update = value;
    },
    arguments: argumentsList,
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
    lockVault: () => {
      vault = { ...vault, locked: true };
      announceVault();
    },
    requestCommand: () => {
      requests = [
        {
          id: 'approval-1',
          name: 'anyterm__run_command',
          client: 'Fixture MCP',
          connectionId: 'host-1',
          hostLabel: 'ssh.example.test:22',
          sessionId: 'fixture-terminal',
          command: 'pwd',
        },
      ];
      announceMcp();
    },
  };

  Object.assign(window, {
    isTauri: true,
    __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
    __TAURI_INTERNALS__: {
      transformCallback: (callback: (_payload: unknown) => void) => {
        ++callbackId;
        callbacks.set(callbackId, callback);
        return callbackId;
      },
      unregisterCallback: (id: number) => callbacks.delete(id),
      invoke: async (
        command: string,
        args: {
          id?: string;
          rid?: number;
          host?: { id: string };
          keychain?: { id: string; type: string; material?: unknown };
          mode?: string;
          passphrase?: string;
          diagnostics?: boolean;
          handler?: number;
          event?: string;
          approvedSessionId?: string | null;
          access?: typeof access;
          onEvent?: { id: number };
        },
      ) => {
        calls.push(command);
        argumentsList.push([command, args]);
        const pending = deferred.get(command);
        deferred.delete(command);
        if (pending) await pending;

        switch (command) {
          case 'list_hosts':
            if (failHostLoad) {
              failHostLoad = false;
              throw new Error('Fixture could not load hosts');
            }
            return Array.from(hosts.values());
          case 'save_host':
            if (args.host) hosts.set(args.host.id, args.host);
            return;
          case 'remove_host':
            if (args.id) hosts.delete(args.id);
            return;
          case 'list_keychains':
            return Array.from(keychains.values());
          case 'save_keychain': {
            if (!args.keychain) return;
            const { material: _, ...metadata } = args.keychain;
            const saved = {
              ...metadata,
              secretRef: { id: `vault-${metadata.id}`, kind: metadata.type, createdAt: 1 },
            };
            keychains.set(metadata.id, saved);
            return saved;
          }
          case 'remove_keychain':
            if (args.id) keychains.delete(args.id);
            return;
          case 'vault_status':
          case 'vault_retry_keychain_cleanup':
            return vault;
          case 'vault_change_mode':
            if (args.mode) {
              vault = { ...vault, mode: args.mode, locked: false };
              announceVault();
            }
            return vault;
          case 'vault_lock':
            window.anytermFixture.lockVault();
            return vault;
          case 'vault_unlock':
            if (args.passphrase !== 'test fixture passphrase') {
              throw new Error('VAULT_INVALID_PASSPHRASE');
            }
            vault = { ...vault, locked: false };
            announceVault();
            return vault;
          case 'ssh_test_connection':
          case 'ssh_disconnect':
          case 'ssh_write':
          case 'ssh_resize':
          case 'validate_assistant_suggestion':
          case 'plugin:event|unlisten':
            return;
          case 'plugin:event|listen':
            if (args.event && args.handler !== undefined) {
              const registered = listeners.get(args.event) ?? new Set<number>();
              registered.add(args.handler);
              listeners.set(args.event, registered);
            }
            return args.handler;
          case 'ssh_connect':
            callbacks.get(args.onEvent!.id)?.({ index: 0, message: btoa('\x1b[?2004hfixture$ ') });
            return 'example';
          case 'get_assistant_provider':
            return assistant
              ? { kind: 'ollama', model: 'fixture', endpoint: 'http://127.0.0.1:11434' }
              : null;
          case 'get_anyterm_account':
            return {
              signedIn: hasUltimate,
              signingIn,
              ultimate: hasUltimate,
              expiresAt: null,
              error: null,
            };
          case 'start_anyterm_sign_in':
            signingIn = true;
            return;
          case 'sign_out_anyterm':
            hasUltimate = false;
            signingIn = false;
            return;
          case 'assistant_terminal_excerpt':
            return 'API_TOKEN=[redacted]\nexample error';
          case 'get_agent_context_usage':
            return { usedTokens, capacity: 4000 };
          case 'compact_agent_session':
            usedTokens = 45;
            return { usedTokens, capacity: 4000 };
          case 'run_agent_loop': {
            const stream = callbacks.get(args.onEvent!.id);
            usedTokens = 120;
            stream?.({ index: 0, message: { kind: 'delta', content: 'Here is a suggestion.' } });
            stream?.({
              index: 1,
              message: {
                kind: 'suggestion',
                suggestion: { command: 'pwd', explanation: 'Show the current directory.' },
              },
            });
            stream?.({
              index: 2,
              message: { kind: 'context', usage: { usedTokens, capacity: 4000 } },
            });
            stream?.({ index: 3, end: true });
            return;
          }
          case 'get_mcp_state':
            return mcpStatus();
          case 'save_mcp_access':
            access = args.access!;
            revision++;
            return mcpStatus();
          case 'get_mcp_audit':
            return audit;
          case 'resolve_mcp_request':
            requests = [];
            audit.unshift({
              time: Date.now(),
              client: 'Fixture MCP',
              operation: 'anyterm__run_command',
              connectionId: 'host-1',
              decision: args.approvedSessionId ? 'approved' : 'denied',
              status: args.approvedSessionId ? 409 : 403,
            });
            announceMcp();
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
