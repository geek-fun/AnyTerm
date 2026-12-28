import type {
  DesktopTerminationReason,
  DesktopWindowMode,
  PaneBounds,
  PaneTree,
  SavedLayoutPane,
  SplitDirection,
  SplitPathStep,
  SplitSeparator,
  TerminalTab,
  WorkspaceLayout,
  WorkspaceSession,
} from '@/store/sessionStore';

export const LAYOUT_V2_KEY = 'anyterm.workspaceLayout.v2';
export const LAYOUT_V1_KEY = 'anyterm.terminalLayout.v1';

export const clampRatio = (ratio?: number) => {
  if (typeof ratio !== 'number' || !Number.isFinite(ratio)) return 0.5;
  return Math.min(0.85, Math.max(0.15, ratio));
};

const rewriteTree = (tree: PaneTree, id: string, replacement?: PaneTree): PaneTree | undefined => {
  if (typeof tree === 'string') return tree === id ? replacement : tree;
  const first = rewriteTree(tree.first, id, replacement);
  const second = rewriteTree(tree.second, id, replacement);
  return first && second ? { ...tree, first, second } : (first ?? second);
};

export const replacePane = (tree: PaneTree, id: string, replacement?: PaneTree) => {
  if (replacement !== undefined && !terminalPanes(tree).some(p => p.id === id)) return;
  return rewriteTree(tree, id, replacement);
};

export const swapInTree = (tree: PaneTree, a: string, b: string): PaneTree => {
  if (typeof tree === 'string') {
    if (tree === a) return b;
    if (tree === b) return a;
    return tree;
  }
  return {
    ...tree,
    first: swapInTree(tree.first, a, b),
    second: swapInTree(tree.second, a, b),
  };
};

export const updateRatioAtPath = (
  tree: PaneTree,
  path: readonly SplitPathStep[],
  ratio: number,
): PaneTree => {
  if (typeof tree === 'string') return tree;
  if (!path.length) return { ...tree, ratio: clampRatio(ratio) };
  const [head, ...rest] = path;
  return head === 'first'
    ? { ...tree, first: updateRatioAtPath(tree.first, rest, ratio) }
    : { ...tree, second: updateRatioAtPath(tree.second, rest, ratio) };
};

export const terminalPanes = (
  tree: PaneTree,
  bounds: PaneBounds = { left: 0, top: 0, width: 100, height: 100 },
): { id: string; bounds: PaneBounds }[] => {
  if (typeof tree === 'string') return [{ id: tree, bounds }];
  const ratio = clampRatio(tree.ratio);
  const side = tree.direction === 'side';
  const firstWidth = side ? bounds.width * ratio : bounds.width;
  const firstHeight = side ? bounds.height : bounds.height * ratio;
  const secondWidth = side ? bounds.width - firstWidth : bounds.width;
  const secondHeight = side ? bounds.height : bounds.height - firstHeight;
  return [
    ...terminalPanes(tree.first, {
      left: bounds.left,
      top: bounds.top,
      width: firstWidth,
      height: firstHeight,
    }),
    ...terminalPanes(tree.second, {
      left: bounds.left + (side ? firstWidth : 0),
      top: bounds.top + (side ? 0 : firstHeight),
      width: secondWidth,
      height: secondHeight,
    }),
  ];
};

export const splitSeparators = (
  tree: PaneTree,
  bounds: PaneBounds = { left: 0, top: 0, width: 100, height: 100 },
  path: SplitPathStep[] = [],
): SplitSeparator[] => {
  if (typeof tree === 'string') return [];
  const ratio = clampRatio(tree.ratio);
  const side = tree.direction === 'side';
  const firstWidth = side ? bounds.width * ratio : bounds.width;
  const firstHeight = side ? bounds.height : bounds.height * ratio;
  const secondWidth = side ? bounds.width - firstWidth : bounds.width;
  const secondHeight = side ? bounds.height : bounds.height - firstHeight;
  const current: SplitSeparator = {
    key: path.join('.') || 'root',
    path,
    direction: tree.direction,
    ratio,
    bounds,
  };
  return [
    current,
    ...splitSeparators(
      tree.first,
      { left: bounds.left, top: bounds.top, width: firstWidth, height: firstHeight },
      [...path, 'first'],
    ),
    ...splitSeparators(
      tree.second,
      {
        left: bounds.left + (side ? firstWidth : 0),
        top: bounds.top + (side ? 0 : firstHeight),
        width: secondWidth,
        height: secondHeight,
      },
      [...path, 'second'],
    ),
  ];
};

export const serializeSafeLayout = (
  tabs: readonly Pick<TerminalTab, 'tree' | 'focusedId'>[],
  sessions: readonly WorkspaceSession[],
  activeId: string,
): WorkspaceLayout | null => {
  const safeIds = new Set<string>();
  const panes: SavedLayoutPane[] = [];

  for (const s of sessions) {
    if (s.kind === 'local') {
      safeIds.add(s.id);
      panes.push({ id: s.id, kind: 'local', shell: s.shell.id });
    } else if (s.kind === 'ssh' && s.connection.id) {
      safeIds.add(s.id);
      panes.push({
        id: s.id,
        kind: 'ssh',
        hostId: s.hostId ?? s.connection.hostId,
        connectionId: s.connection.id,
        host: s.connection.id,
        tmux: s.tmux
          ? { id: s.tmux.id, server: s.tmux.server, created: s.tmux.created }
          : undefined,
        lastVerifiedCwd: s.lastVerifiedCwd,
      });
    } else if ((s.kind === 'rdp' || s.kind === 'vnc') && s.connectionId && !s.quickConnect) {
      // Never persist unsaved quick-connect endpoints, passwords, frames, or sharing state.
      safeIds.add(s.id);
      panes.push({
        id: s.id,
        kind: s.kind,
        hostId: s.hostId,
        connectionId: s.connectionId,
        parentPaneId: s.parentSshSessionId,
        viewOnly: s.viewOnly,
        windowMode: s.windowMode as DesktopWindowMode,
        lastTermination: s.termination?.reason as DesktopTerminationReason | undefined,
      });
    } else if (s.kind === 'files' && s.connectionId) {
      safeIds.add(s.id);
      panes.push({
        id: s.id,
        kind: 'files',
        hostId: s.hostId,
        connectionId: s.connectionId,
        parentPaneId: s.parentSshSessionId,
      });
    }
  }

  if (!panes.length) return null;

  const pruneTree = (node: PaneTree): PaneTree | undefined => {
    if (typeof node === 'string') return safeIds.has(node) ? node : undefined;
    const first = pruneTree(node.first);
    const second = pruneTree(node.second);
    return first && second
      ? {
          direction: node.direction as SplitDirection,
          ratio: clampRatio(node.ratio),
          first,
          second,
        }
      : (first ?? second);
  };

  const safeTabs: Pick<TerminalTab, 'tree' | 'focusedId'>[] = [];
  for (const tab of tabs) {
    const pruned = pruneTree(tab.tree);
    if (!pruned) continue;
    const flat = terminalPanes(pruned);
    const focusedId = flat.some(p => p.id === tab.focusedId) ? tab.focusedId : flat[0].id;
    safeTabs.push({ tree: pruned, focusedId });
  }
  if (!safeTabs.length) return null;

  return {
    version: 2,
    tabs: safeTabs,
    panes,
    activeId: safeIds.has(activeId) ? activeId : safeTabs[0].focusedId,
  };
};

export const parseStoredLayout = (
  rawV2: string | null,
  rawV1: string | null,
  maxTabs = 20,
  maxV1 = 10,
): WorkspaceLayout | undefined => {
  const decode = (raw: string | null, legacy: boolean): WorkspaceLayout | undefined => {
    if (!raw) return;
    try {
      const value = JSON.parse(raw);
      const limit = legacy ? maxV1 : maxTabs;
      if (
        !value ||
        (!legacy && value.version !== 2) ||
        !Array.isArray(value.tabs) ||
        !Array.isArray(value.panes) ||
        !value.panes.length ||
        !value.tabs.length ||
        value.tabs.length > limit ||
        value.panes.length > limit
      )
        return;
      const ids = new Set<string>();
      const panes = [];
      for (const pane of value.panes) {
        if (!pane || typeof pane.id !== 'string' || !pane.id || ids.has(pane.id)) return;
        ids.add(pane.id);
        const kind = legacy ? (pane.shell ? 'local' : 'ssh') : pane.kind;
        if (!['local', 'ssh', 'rdp', 'vnc', 'files'].includes(kind)) return;
        if (
          [
            pane.shell,
            pane.host,
            pane.hostId,
            pane.connectionId,
            pane.parentPaneId,
            pane.lastVerifiedCwd,
          ].some(v => v != null && typeof v !== 'string')
        )
          return;
        if (pane.viewOnly != null && typeof pane.viewOnly !== 'boolean') return;
        if (
          pane.tmux != null &&
          ![pane.tmux.id, pane.tmux.server, pane.tmux.created].every(
            n => Number.isSafeInteger(n) && n >= 0,
          )
        )
          return;
        panes.push(
          legacy
            ? {
                id: pane.id,
                kind,
                host: pane.host,
                connectionId: pane.host,
                shell: pane.shell,
                tmux: pane.tmux,
              }
            : pane,
        );
      }
      let budget = limit * 2;
      const validNode = (node: PaneTree): boolean =>
        --budget >= 0 &&
        (typeof node === 'string'
          ? !!node
          : !!node &&
            (node.direction === 'side' || node.direction === 'below') &&
            validNode(node.first) &&
            validNode(node.second));
      for (const tab of value.tabs)
        if (!tab || !validNode(tab.tree) || typeof tab.focusedId !== 'string') return;
      return {
        version: 2,
        tabs: value.tabs,
        panes,
        activeId: typeof value.activeId === 'string' ? value.activeId : '',
      };
    } catch {
      return;
    }
  };
  return decode(rawV2, false) ?? decode(rawV1, true);
};

export const eligibleBroadcastIds = (
  tree: PaneTree,
  sessions: readonly Pick<WorkspaceSession, 'id' | 'kind'>[],
) => {
  const inTab = new Set(terminalPanes(tree).map(p => p.id));
  return sessions
    .filter(s => inTab.has(s.id) && (s.kind === 'ssh' || s.kind === 'local'))
    .map(s => s.id);
};
