import {
  computeJellyScale,
  DEFAULT_LIQUID_SPRING,
  retargetLiquidState,
  snapLiquidState,
  stepLiquidIndicator,
} from '@/utils/liquidSpring';

describe('liquidSpring', () => {
  it('stretches the leading edge ahead of the trailing edge during horizontal travel', () => {
    const start = snapLiquidState({ left: 0, top: 0, width: 80, height: 32 });
    const target = { left: 120, top: 0, width: 80, height: 32 };
    const { state, frame } = stepLiquidIndicator(retargetLiquidState(start, target), target, 0.016);

    expect(frame.settled).toBe(false);
    expect(state.right.vel).toBeGreaterThan(state.left.vel);
    expect(frame.rect.width).toBeGreaterThan(80);
    expect(frame.scaleY).toBeLessThanOrEqual(1);
    expect(frame.scaleY).toBeGreaterThanOrEqual(0.9);
  });

  it('converges and settles exactly on the target rect', () => {
    let state = retargetLiquidState(snapLiquidState({ left: 10, top: 8, width: 36, height: 36 }), {
      left: 10,
      top: 160,
      width: 36,
      height: 36,
    });
    const target = { left: 10, top: 160, width: 36, height: 36 };
    let settled = false;
    let finalRect = target;

    for (let i = 0; i < 120; i++) {
      const next = stepLiquidIndicator(state, target, 0.016, DEFAULT_LIQUID_SPRING);
      state = next.state;
      finalRect = next.frame.rect;
      if (next.frame.settled) {
        settled = true;
        break;
      }
    }

    expect(settled).toBe(true);
    expect(finalRect).toEqual(target);
  });

  it('supports zero jelly intensity for rigid bar indicators', () => {
    const start = snapLiquidState({ left: 0, top: 8, width: 2, height: 20 });
    const target = { left: 0, top: 88, width: 2, height: 20 };
    const next = stepLiquidIndicator(retargetLiquidState(start, target), target, 0.016, {
      ...DEFAULT_LIQUID_SPRING,
      jellyIntensity: 0,
    });

    expect(computeJellyScale(next.state, 0)).toEqual({ scaleX: 1, scaleY: 1 });
    expect(next.frame.scaleX).toBe(1);
    expect(next.frame.scaleY).toBe(1);
  });

  it('bounds trailing stretch across long non-adjacent vertical jumps', () => {
    const start = snapLiquidState({ left: 8, top: 80, width: 160, height: 36 });
    const target = { left: 8, top: 680, width: 160, height: 36 };
    let state = retargetLiquidState(start, target);
    let maxHeight = 0;

    for (let i = 0; i < 60; i++) {
      const next = stepLiquidIndicator(state, target, 0.016, DEFAULT_LIQUID_SPRING);
      state = next.state;
      maxHeight = Math.max(maxHeight, next.frame.rect.height);
      if (next.frame.settled) break;
    }

    expect(maxHeight).toBeLessThanOrEqual(target.height + 18.1);
  });
});
