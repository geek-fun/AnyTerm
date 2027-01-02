import { chooseCommand } from './palette';
import { focusStep } from './keyboard';
import { expect, test } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';

test('navigation pages and open tabs share a unified 40px top bar and desktop right columns reach y=0', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.addInitScript(installDesktopFixture, { platform: 'macos', assistant: true });
  await page.goto('/');

  const bar = page.locator('.app-main-bar');
  await expect(bar).toBeVisible();
  expect((await bar.boundingBox())?.height).toBe(40);
  expect((await bar.boundingBox())?.y).toBe(0);
  const mainActions = page.locator('#app-main-bar-actions');
  const shellActions = page.locator('.app-main-bar-shell-actions');
  const barBox = (await bar.boundingBox())!;
  const shellActionsBox = (await shellActions.boundingBox())!;
  expect(shellActionsBox.x + shellActionsBox.width).toBeGreaterThan(barBox.x + barBox.width - 24);
  await expect(
    shellActions.getByRole('button', { name: 'Local terminal', exact: true }),
  ).toHaveCount(0);
  await expect(
    shellActions.getByRole('button', { name: 'Command palette', exact: true }),
  ).toBeVisible();
  await expect(
    page.locator('.sidebar').getByRole('button', { name: 'Local terminal', exact: true }),
  ).toHaveCount(0);
  await expect(
    page.locator('.sidebar').getByRole('button', { name: 'Command palette', exact: true }),
  ).toHaveCount(0);

  // Keychains 3rd column on Home reaches y=0 and owns Add keychain + toggle icon buttons
  const keychainsHeader = page.locator('.keychains-shell-header');
  await expect(keychainsHeader).toBeVisible();
  expect((await keychainsHeader.boundingBox())?.y).toBe(0);
  expect((await keychainsHeader.boundingBox())?.height).toBe(40);
  await expect(mainActions.getByRole('button', { name: 'Keychains', exact: true })).toHaveCount(0);
  await expect(mainActions.getByRole('button', { name: 'Add keychain', exact: true })).toHaveCount(
    0,
  );
  const addKeychain = keychainsHeader.getByRole('button', { name: 'Add keychain', exact: true });
  const closeKeychains = keychainsHeader.getByRole('button', {
    name: 'Close keychains',
    exact: true,
  });
  await expect(keychainsHeader.locator('svg.lucide-key-round')).toBeVisible();
  await expect(addKeychain).toBeVisible();
  await expect(closeKeychains).toBeVisible();
  await closeKeychains.hover();
  const hoverTooltip = page.getByRole('tooltip', { includeHidden: true });
  await expect(hoverTooltip).toHaveText('Close keychains');
  await expect(hoverTooltip).toBeVisible();
  await closeKeychains.click();
  await expect(mainActions.getByRole('button', { name: 'Keychains', exact: true })).toBeVisible();
  await expect(mainActions.locator('#home-keychain-count')).toHaveText('1');
  await mainActions.getByRole('button', { name: 'Keychains', exact: true }).click();
  await expect(
    keychainsHeader.getByRole('button', { name: 'Close keychains', exact: true }),
  ).toBeVisible();

  // Connect to host and check merged 40px Terminal bar + full-height dock column + no overflow at 900px
  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  await expect(page.locator('.session-tabs')).toBeVisible();
  expect((await bar.boundingBox())?.height).toBe(40);
  expect((await bar.boundingBox())?.y).toBe(0);
  await page.getByRole('button', { name: 'Toggle Assistant panel' }).click();
  const dockHeader = page.locator('.terminal-dock-header');
  await expect(dockHeader).toBeVisible();
  expect((await dockHeader.boundingBox())?.y).toBe(0);
  expect((await dockHeader.boundingBox())?.height).toBe(40);
  const sessionHeader = page.locator('.session-header');
  expect((await sessionHeader.boundingBox())?.height).toBeLessThanOrEqual(40);
  // The dock can crowd the session identity without a viewport resize.
  const status = sessionHeader.getByRole('status');
  await expect(status).toHaveText('Connected');
  await expect(status).toHaveCSS('width', '6px');
  await page.getByRole('button', { name: 'Hide Assistant panel' }).click();
  await expect(status).toHaveCSS('width', '6px');
  await page.getByRole('button', { name: 'Toggle Assistant panel' }).click();
  await expect(status).toHaveCSS('width', '6px');
  await page.setViewportSize({ width: 900, height: 600 });
  await expect(page.locator('.session-tabs')).toBeVisible();
  await expect
    .poll(async () => (await page.locator('.session-tabs').boundingBox())?.width ?? 0)
    .toBeGreaterThan(80);
  await expect.poll(() => bar.evaluate(el => el.scrollWidth - el.clientWidth)).toBe(0);
  await page.setViewportSize({ width: 1280, height: 800 });

  // Monitoring, Agents, Settings all keep exact 40px AppMainBar
  for (const name of ['Monitoring', 'Agents', 'Settings'] as const) {
    await page.getByRole('link', { name, exact: true }).click();
    await expect(page.getByRole('heading', { name, exact: true })).toBeVisible();
    expect((await bar.boundingBox())?.height).toBe(40);
    expect((await bar.boundingBox())?.y).toBe(0);
  }
  // Settings must not show duplicate Settings title or generic section subtitle
  await expect(page.locator('.settings-sidebar h1')).toHaveCount(0);
  await expect(page.locator('.settings-panel-header p')).toHaveCount(0);
});

test('macOS keeps the sidebar control beside the traffic lights as the rail shrinks', async ({
  page,
  browserName,
}) => {
  await page.setViewportSize({ width: 1200, height: 800 });
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await page.addInitScript(installDesktopFixture, { platform: 'macos' });
  await page.goto('/');
  const toggle = page.getByRole('button', { name: /sidebar/ });
  const home = page.getByRole('link', { name: 'Hosts', exact: true });
  const title = page.getByRole('heading', { name: 'Hosts', exact: true });
  await expect(toggle).toHaveAccessibleName('Collapse sidebar');
  await expect(toggle).toHaveAttribute('aria-controls', 'app-navigation');
  await expect(page.locator('.window-controls')).toHaveCount(0);
  const anchor = (await toggle.boundingBox())!;
  expect(anchor.x).toBeGreaterThanOrEqual(84);
  expect(anchor.y + anchor.height / 2).toBe(20);
  expect((await home.boundingBox())!.y).toBe(48);
  await toggle.hover();
  await expect(page.getByRole('tooltip', { includeHidden: true })).toHaveText('Collapse sidebar');
  await page.mouse.down();
  expect(await toggle.evaluate(el => getComputedStyle(el, '::after').opacity)).not.toBe('0');
  await expect(toggle).toHaveAttribute('aria-expanded', 'true');
  await page.mouse.up();
  await expect(toggle).toHaveAccessibleName('Expand sidebar');
  await expect(toggle).toHaveAttribute('aria-expanded', 'false');
  expect(await toggle.boundingBox()).toEqual(anchor);
  expect((await title.boundingBox())!.x).toBeGreaterThanOrEqual(anchor.x + anchor.width + 8);
  expect((await home.boundingBox())!.y).toBe(48);
  await expect(page.locator('.app-shell')).toHaveCSS('transition-duration', '0s');
  await toggle.focus();
  await page.keyboard.press(focusStep(browserName));
  await expect(home).toBeFocused();
  await page.keyboard.press(focusStep(browserName, true));
  await expect(toggle).toBeFocused();
  await expect(toggle).toHaveCSS('outline-width', '2px');
  await page.keyboard.press('Enter');
  await expect(toggle).toHaveAttribute('aria-expanded', 'true');
  expect(await toggle.boundingBox()).toEqual(anchor);
  await expect(toggle).toBeFocused();
});

test('compact macOS keeps the toggle above the full-width navigation and centers icons', async ({
  page,
}) => {
  await page.setViewportSize({ width: 400, height: 680 });
  await page.addInitScript(() => localStorage.setItem('lang', 'zhCN'));
  await page.addInitScript(installDesktopFixture, { platform: 'macos' });
  await page.goto('/');
  const toggle = page.getByRole('button', { name: '隐藏导航文字' });
  const anchor = (await toggle.boundingBox())!;
  expect(anchor.x).toBeGreaterThanOrEqual(84);
  const nav = page.locator('#app-navigation');
  const navBox = (await nav.boundingBox())!;
  expect(navBox.x).toBeLessThan(24);
  expect(navBox.width).toBeGreaterThan(360);
  expect(navBox.y).toBeGreaterThanOrEqual(anchor.y + anchor.height);
  await toggle.click();
  expect(await page.getByRole('button', { name: '显示导航文字' }).boundingBox()).toEqual(anchor);
  const links = nav.getByRole('link');
  await expect(links).toHaveCount(3);
  for (const link of await links.all()) {
    const box = (await link.boundingBox())!;
    const icon = (await link.locator('svg').boundingBox())!;
    expect(Math.abs(icon.x + icon.width / 2 - box.x - box.width / 2)).toBeLessThan(1);
  }
});

test('empty Home renders minimal landing state without redundant table headers or lines', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'No hosts yet', exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Add host', exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Import hosts', exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Add or transfer hosts' })).toHaveCount(0);
  await expect(page.locator('#home-hosts table')).toHaveCount(0);
  await expect(page.locator('#home-keychains ul.keychain-list')).toHaveCount(0);
  await expect(page.getByRole('link', { name: 'Sessions', exact: true })).toHaveCount(0);
  await expect(page.locator('.session-tabs')).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Open SFTP', exact: true })).toHaveCount(0);
});

test('Windows shell mounts window controls at top-rightmost visible pane and keeps them anchored', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1200, height: 800 });
  await page.addInitScript(installDesktopFixture, { platform: 'windows' });
  await page.goto('/');
  const toggle = page.getByRole('button', { name: /sidebar/ });
  const anchor = (await toggle.boundingBox())!;
  const homeIcon = (await page.locator('#app-navigation a svg').first().boundingBox())!;
  expect(anchor.x + anchor.width / 2).toBe(homeIcon.x + homeIcon.width / 2);
  expect(anchor.y + anchor.height / 2).toBe(20);
  await toggle.click();
  await expect(page.locator('.sidebar')).toHaveCSS('width', '52px');
  expect(await toggle.boundingBox()).toEqual(anchor);
  const winClose = page.getByRole('button', { name: 'Close', exact: true });
  await expect(winClose).toBeVisible();
  const winCloseBox = (await winClose.boundingBox())!;
  expect(winCloseBox.y).toBe(0);
  expect(Math.round(winCloseBox.x + winCloseBox.width)).toBe(1200);
  await expect(page.locator('.linux-resize-handle')).toHaveCount(0);

  await page.getByRole('button', { name: 'Close keychains', exact: true }).click();
  await expect(winClose).toBeVisible();
  await expect.poll(async () => (await winClose.boundingBox())?.y).toBe(0);
  await expect
    .poll(async () => {
      const box = await winClose.boundingBox();
      return box ? Math.round(box.x + box.width) : 0;
    })
    .toBe(1200);
});

test('Linux shell mounts window controls and 8 edge resize handles', async ({ page }) => {
  await page.setViewportSize({ width: 1200, height: 800 });
  await page.addInitScript(installDesktopFixture, { platform: 'linux' });
  await page.goto('/');
  await expect(page.locator('.window-controls')).toBeVisible();
  await expect(page.locator('.linux-resize-handle')).toHaveCount(8);

  // Compact sidebar keeps row height steady when Linux window controls mount in compact header
  await page.setViewportSize({ width: 385, height: 641 });
  const main = page.getByRole('main');
  const top = (await main.boundingBox())!.y;
  const toggle = page.getByRole('button', { name: 'Hide navigation labels' });
  await toggle.press('Space');
  await expect(page.locator('.sidebar-window-controls')).toBeVisible();
  expect((await main.boundingBox())!.y).toBe(top);
});

test('liquid indicators glide smoothly across nav, settings, tabs, and segmented controls', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1200, height: 800 });
  await page.addInitScript(installDesktopFixture, { platform: 'macos' });
  await page.goto('/');

  // Settings sidebar liquid pill glides vertically
  await page.getByRole('link', { name: 'Settings', exact: true }).click();
  const settingsPill = page.locator('.settings-liquid-pill');
  await expect(settingsPill).toBeVisible();
  const initialTop = await settingsPill.evaluate(el => el.getBoundingClientRect().top);
  const terminal = page
    .locator('.settings-sidebar')
    .getByRole('link', { name: 'Terminal settings', exact: true });
  await terminal.click();
  const destination = await terminal.evaluate(el => el.getBoundingClientRect().top);
  expect(destination).toBeGreaterThan(initialTop);
  await expect
    .poll(() => settingsPill.evaluate(el => el.getBoundingClientRect().top))
    .toBeCloseTo(destination, 0);

  // Agents segmented control liquid pill glides horizontally
  await page.getByRole('link', { name: 'Agents', exact: true }).click();
  const segPill = page.locator('.segmented-liquid-pill');
  await expect(segPill).toBeVisible();
  const segLeft = await segPill.evaluate(el => el.getBoundingClientRect().left);
  await page.getByRole('button', { name: 'Client access', exact: true }).click();
  await expect
    .poll(() => segPill.evaluate(el => el.getBoundingClientRect().left))
    .toBeGreaterThan(segLeft + 20);

  // Dialog TabsList liquid pill glides and elevates properly in dark mode
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.getByRole('link', { name: 'Hosts', exact: true }).click();
  await page.getByRole('button', { name: 'Add or transfer hosts' }).click();
  await page.getByRole('menuitem', { name: 'Add host' }).click();
  const dialog = page.getByRole('dialog', { name: 'Add host', exact: true });
  await dialog.getByRole('button', { name: 'Add connection' }).click();
  await page.getByRole('menuitem', { name: /SSH/ }).click();
  const tabsPill = dialog.locator('.tabs-liquid-pill');
  await expect(tabsPill).toBeVisible();
  const tabLeft = await tabsPill.evaluate(el => el.getBoundingClientRect().left);
  await dialog.getByRole('tab', { name: 'AI', exact: true }).click();
  await expect
    .poll(() => tabsPill.evaluate(el => el.getBoundingClientRect().left))
    .toBeGreaterThan(tabLeft + 20);
  // Active tab pill should use elevated selection color, not sunken black background
  const pillBg = await tabsPill.evaluate(el => getComputedStyle(el).backgroundColor);
  const dialogBg = await dialog.evaluate(el => getComputedStyle(el).backgroundColor);
  expect(pillBg).not.toBe(dialogBg);
  await page.keyboard.press('Escape');

  // Terminal session tab liquid pill glides between SSH and Local tabs
  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  await expect(page.locator('.session-tab-liquid-pill')).toBeVisible();
  const initialTabLeft = await page
    .locator('.session-tab-liquid-pill')
    .evaluate(el => el.getBoundingClientRect().left);
  await chooseCommand(page, 'Open local terminal');
  await expect
    .poll(() =>
      page.locator('.session-tab-liquid-pill').evaluate(el => el.getBoundingClientRect().left),
    )
    .toBeGreaterThan(initialTabLeft + 40);
});
