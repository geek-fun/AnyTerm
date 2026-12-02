import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: './tests/ui',
  testMatch: '**/*.pw.ts',
  use: {
    baseURL: 'http://127.0.0.1:4185',
    browserName: 'chromium',
    locale: 'en-US',
    viewport: { width: 1200, height: 750 },
  },
  webServer: {
    command: 'npm run preview -- --host 127.0.0.1 --port 4185 --strictPort',
    url: 'http://127.0.0.1:4185',
  },
});
