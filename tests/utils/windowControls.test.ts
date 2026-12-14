import { shouldReserveMacTrafficLightInset } from '@/composables/useWindowControls';

describe('shouldReserveMacTrafficLightInset', () => {
  it('reserves macOS traffic light inset only on macOS desktop non-fullscreen', () => {
    expect(shouldReserveMacTrafficLightInset(true, false, true)).toBe(true);
    expect(shouldReserveMacTrafficLightInset(true, true, true)).toBe(false);
    expect(shouldReserveMacTrafficLightInset(false, false, true)).toBe(false);
    expect(shouldReserveMacTrafficLightInset(true, false, false)).toBe(false);
  });
});
