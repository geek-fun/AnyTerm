import {
  computeStreamingSignature,
  decideStickOnScroll,
  isNearBottom,
  isStatusDoneTransition,
  shouldScrollOnAppend,
} from '@/common/scrollStickiness';

describe('scrollStickiness', () => {
  it('detects near-bottom within threshold', () => {
    expect(isNearBottom(1000, 568, 400)).toBe(true);
    expect(isNearBottom(1000, 567, 400)).toBe(false);
  });

  it('releases stickiness on deliberate upward scroll with unchanged geometry', () => {
    const prev = { top: 600, height: 1000, viewportHeight: 400 };
    const next = { top: 520, height: 1000, viewportHeight: 400 };
    expect(decideStickOnScroll(next, prev)).toBe('release');
  });

  it('keeps stickiness during layout height churn', () => {
    const prev = { top: 500, height: 900, viewportHeight: 400 };
    const next = { top: 480, height: 1100, viewportHeight: 400 };
    expect(decideStickOnScroll(next, prev)).toBe('keep');
  });

  it('resumes stickiness when user scrolls back to bottom', () => {
    const prev = { top: 450, height: 1000, viewportHeight: 400 };
    const next = { top: 580, height: 1000, viewportHeight: 400 };
    expect(decideStickOnScroll(next, prev)).toBe('stick');
  });

  it('gates append auto-scroll and streaming signature changes cleanly', () => {
    expect(shouldScrollOnAppend(true, 3, 2)).toBe(true);
    expect(shouldScrollOnAppend(false, 3, 2)).toBe(false);
    expect(shouldScrollOnAppend(true, 2, 2)).toBe(false);

    const a = computeStreamingSignature({
      response: 'hello',
      thinking: 'step',
      status: 'streaming',
      toolCalls: [{ status: 'running', resultLength: 0, requiresConfirmation: false }],
    });
    const b = computeStreamingSignature({
      response: 'hello',
      thinking: 'step',
      status: 'streaming',
      toolCalls: [{ status: 'completed', resultLength: 42, requiresConfirmation: false }],
    });
    expect(a).not.toEqual(b);
    expect(isStatusDoneTransition('streaming', 'done')).toBe(true);
    expect(isStatusDoneTransition('done', 'done')).toBe(false);
  });
});
