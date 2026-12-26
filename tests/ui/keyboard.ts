// WebKit on macOS uses Option+Tab to include buttons and links in keyboard traversal.
export const focusStep = (browser: string, reverse = false) =>
  (browser === 'webkit' && process.platform === 'darwin' ? 'Alt+' : '') +
  (reverse ? 'Shift+Tab' : 'Tab');
