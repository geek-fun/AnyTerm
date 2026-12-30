import { invoke, isTauri } from '@tauri-apps/api/core';
import { shallowRef } from 'vue';

export const mcpToolGrants = [
  { id: 'sftpList', label: 'assistant.toolSftpList' },
  { id: 'sftpRead', label: 'assistant.toolSftpRead' },
  { id: 'sftpWrite', label: 'assistant.toolSftpWrite' },
  { id: 'hostResources', label: 'assistant.toolHostResources' },
  { id: 'listForwardingRules', label: 'assistant.toolListForwarding' },
] as const;
export type McpTools = Partial<Record<(typeof mcpToolGrants)[number]['id'], boolean>>;
export type Grant = McpTools & { readOutput: boolean; openSession: boolean; runCommand: boolean };
export type FileWrite = {
  previous?: string;
  path: string;
  content: string;
  revision?: string | null;
};
export type McpAccess = { enabled: boolean; hosts: Record<string, Grant> };
export type McpRequest = {
  target?: import('./agentTasks').TaskTarget;
  expiresAt?: number;
  id: string;
  name: string;
  client: string;
  connectionId: string;
  hostLabel: string;
  sessionId?: string;
  command?: string;
  background?: boolean;
  fileWrite?: FileWrite | null;
};
export type McpStatus = {
  revision: number;
  access: McpAccess;
  port: number | null;
  shared: string[];
  requests: McpRequest[];
};
export type McpAudit = {
  time: number;
  client: string;
  operation: string;
  connectionId: string | null;
  decision:
    'unrecorded' | 'not_required' | 'pending' | 'approved' | 'denied' | 'timed_out' | 'canceled';
  status: number;
};

export const mcpState = shallowRef<McpStatus>({
  revision: 0,
  access: { enabled: false, hosts: {} },
  port: null,
  shared: [],
  requests: [],
});
export const applyMcpState = (state: McpStatus) => {
  if (state.revision >= mcpState.value.revision) mcpState.value = state;
};
export const setTerminalSharing = async (
  connectionId: string,
  sessionId: string,
  shared: boolean,
) => {
  applyMcpState(await invoke<McpStatus>('share_mcp_terminal', { connectionId, sessionId, shared }));
};
export const refreshMcp = async () => {
  if (isTauri()) applyMcpState(await invoke<McpStatus>('get_mcp_state'));
};
export const mcpOperationKey = (operation: string) => {
  const keys: Record<string, string> = {
    anyterm__list_connections: 'mcp.listHosts',
    anyterm__open_session: 'mcp.openSession',
    anyterm__read_terminal_output: 'mcp.readOutput',
    anyterm__command_job: 'continuity.job',
    anyterm__run_command: 'mcp.runCommand',
    anyterm__suggest_command: 'assistant.toolSuggestCommand',
    anyterm__read_tool_output: 'assistant.toolReadToolOutput',
    anyterm__sftp_list: 'assistant.toolSftpList',
    anyterm__sftp_read: 'assistant.toolSftpRead',
    anyterm__sftp_write: 'assistant.toolSftpWrite',
    anyterm__host_resources: 'assistant.toolHostResources',
    anyterm__list_forwarding_rules: 'assistant.toolListForwarding',
  };
  return keys[operation] ?? 'mcp.unknownOperation';
};
