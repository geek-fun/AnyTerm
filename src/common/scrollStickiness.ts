// Pure scroll-decision logic for the Terminal Assistant transcript.
// Extracted with zero DOM access so the sticky-to-bottom contract is unit-tested directly.

export const STICKY_THRESHOLD_PX = 32;
export const SCROLL_UP_THRESHOLD_PX = 2;

export type ScrollStickDecision = 'stick' | 'release' | 'keep';

export type ScrollPosition = {
  top: number;
  height: number;
  viewportHeight: number;
};

export type ScrollableTurn = {
  response?: string;
  thinking?: string;
  status?: string;
  toolCalls?: Array<{
    status: string;
    resultLength?: number;
    requiresConfirmation?: boolean;
  }>;
  suggestionsCount?: number;
};

export const isNearBottom = (
  scrollHeight: number,
  scrollTop: number,
  clientHeight: number,
  threshold: number = STICKY_THRESHOLD_PX,
): boolean => scrollHeight - (scrollTop + clientHeight) <= threshold;

export const decideStickOnScroll = (
  position: ScrollPosition,
  previous: ScrollPosition,
  scrollUpThreshold: number = SCROLL_UP_THRESHOLD_PX,
): ScrollStickDecision => {
  if (position.height !== previous.height || position.viewportHeight !== previous.viewportHeight)
    return 'keep';
  if (isNearBottom(position.height, position.top, position.viewportHeight)) return 'stick';
  if (position.top < previous.top - scrollUpThreshold) return 'release';
  return 'keep';
};

export const shouldScrollOnAppend = (
  stickToBottom: boolean,
  newLen: number,
  oldLen: number,
): boolean => stickToBottom && newLen > oldLen;

export const computeStreamingSignature = (turn: ScrollableTurn | undefined): string => {
  if (!turn) return '';
  const toolSig = (turn.toolCalls ?? [])
    .map(tc => `${tc.status}:${tc.resultLength ?? 0}:${tc.requiresConfirmation ? 1 : 0}`)
    .join(',');
  return `${turn.response?.length ?? 0}:${turn.thinking?.length ?? 0}:${turn.status ?? ''}:${turn.suggestionsCount ?? 0}:${toolSig}`;
};

export const isStatusDoneTransition = (
  oldStatus: string | undefined,
  newStatus: string | undefined,
): boolean => oldStatus !== 'done' && newStatus === 'done';
