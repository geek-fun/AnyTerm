import { expect, test, type Locator, type Page } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';
import { focusStep } from './keyboard';

const openHome = async (page: Page, failInitialHostLoad = false) => {
  await page.addInitScript(installDesktopFixture, { failInitialHostLoad });
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'Hosts', exact: true })).toBeVisible();
  if (!failInitialHostLoad)
    await expect(page.getByText('Example host', { exact: true })).toBeVisible();
};

const holdRequest = (page: Page, command: string) =>
  page.evaluate(name => window.anytermFixture.defer(name), command);

const finishRequest = (page: Page, command: string, failure?: string) =>
  page.evaluate(({ name, failure }) => window.anytermFixture.settle(name, failure), {
    name: command,
    failure,
  });

const callCount = (page: Page, command: string) =>
  page.evaluate(name => window.anytermFixture.calls.filter(call => call === name).length, command);

const pressLayer = (control: Locator) =>
  control.evaluate(el => getComputedStyle(el, '::after').content);

const pressOpacity = (control: Locator) =>
  control.evaluate(el => getComputedStyle(el, '::after').opacity);

const expectSingleFocus = async (control: Locator) => {
  await expect(control).toBeFocused();
  await expect(control).toHaveCSS('outline-style', 'solid');
  await expect(control).toHaveCSS('outline-width', '2px');
  await expect(control).toHaveCSS('outline-offset', '-2px');
  await expect(control).toHaveCSS('border-top-color', 'rgba(0, 0, 0, 0)');
  await expect(control).toHaveCSS('box-shadow', 'none');
};

const sampleWidths = (toggle: Locator, selector: string, reverse = false) =>
  toggle.evaluate(
    async (control, { selector, reverse }) => {
      const element = document.querySelector(selector)!;
      const width = () => element.getBoundingClientRect().width;
      const initial = width();
      const points = [initial];
      let reversed = false;
      control.click();
      const start = performance.now();
      while (performance.now() - start < 350) {
        await new Promise(resolve => requestAnimationFrame(resolve));
        const current = width();
        points.push(current);
        if (reverse && !reversed && current !== initial) {
          control.click();
          reversed = true;
        }
      }
      return points;
    },
    { selector, reverse },
  );

test('host and keychain names edit directly and keychain removal still requires confirmation', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { importedAuth: 'keyFile' });
  await page.goto('/');
  await page.getByRole('button', { name: 'Actions for host Example host' }).click();
  await expect(page.getByRole('menu')).toBeVisible();
  await expect(page.getByRole('menuitem', { name: /^Edit/ })).toHaveCount(0);
  await page.keyboard.press('Escape');
  const key = page.getByRole('button', { name: /^Example keychain/ });
  await key.click();
  await expect(page.getByRole('dialog', { name: 'Edit keychain' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(key).toBeFocused();
  const remove = page.getByRole('button', { name: 'Remove keychain Example keychain' });
  await remove.press('Enter');
  await expect(page.getByRole('alertdialog', { name: 'Remove keychain' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(remove).toBeFocused();
  expect(await callCount(page, 'remove_keychain')).toBe(0);
});

test('pointer-down feedback precedes activation, and input and keyboard focus stay visible', async ({
  page,
  browserName,
}) => {
  await openHome(page);
  const add = page.getByRole('button', { name: 'Add or transfer hosts' });
  const search = page.getByRole('searchbox');
  await add.hover();
  expect(await pressOpacity(add)).toBe('0');
  const initialSize = await add.boundingBox();
  await page.mouse.down();
  expect(await pressLayer(add)).toBe('""');
  await expect.poll(() => pressOpacity(add)).not.toBe('0');
  expect(await add.boundingBox()).toEqual(initialSize);
  await expect(page.getByRole('menu')).toBeHidden();
  await page.getByRole('heading', { name: 'Hosts', exact: true }).hover();
  await page.mouse.up();
  await expect(page.getByRole('menu')).toBeHidden();
  await expect.poll(() => pressOpacity(add)).toBe('0');

  const border = await search.evaluate(el => getComputedStyle(el).borderTopColor);
  await search.click();
  await expectSingleFocus(search);
  await expect(search).not.toHaveCSS('border-top-color', border);
  await page.keyboard.press(focusStep(browserName));
  await expectSingleFocus(add);
  const closeKeychains = page.getByRole('button', { name: 'Close keychains', exact: true });
  await closeKeychains.focus();
  await expectSingleFocus(closeKeychains);
  await expect(closeKeychains).toHaveCSS('transition-property', 'background-color, color');
  await page.keyboard.down('Space');
  expect(await pressLayer(closeKeychains)).toBe('""');
  await page.keyboard.up('Space');
  const openKeychains = page.getByRole('button', { name: 'Keychains', exact: true });
  await expect(openKeychains).toHaveAttribute('aria-expanded', 'false');
  await expectSingleFocus(openKeychains);

  await page.getByRole('link', { name: 'Settings', exact: true }).click();
  const language = page.getByRole('combobox', { name: 'Language' });
  await language.press('Space');
  await expect(page.getByRole('listbox')).toBeVisible();
  const languageTrigger = page.locator('#settings-language');
  await expect(languageTrigger).toHaveAttribute('aria-expanded', 'true');
  expect(await pressLayer(languageTrigger)).toBe('""');
  await page.keyboard.press('Escape');
  await expectSingleFocus(language);
  await page.getByRole('link', { name: 'Appearance' }).click();
  const dark = page.getByRole('radio', { name: 'Dark', exact: true });
  await dark.press('Space');
  await expect(dark).toBeChecked();
  await expectSingleFocus(dark);
});

test('add dialog titles reuse action icons and their fields have one focus stroke', async ({
  page,
  browserName,
}) => {
  await openHome(page);
  const add = page.getByRole('button', { name: 'Add or transfer hosts' });
  await add.click();
  await page.getByRole('menuitem', { name: 'Add host' }).click();
  const host = page.getByRole('dialog', { name: 'Add host', exact: true });
  await expect(host).not.toHaveAttribute('aria-describedby');
  await expect(host.getByText('Save an SSH address and choose how to sign in.')).toHaveCount(0);
  await expect(
    host
      .getByRole('heading', { name: 'Add host' })
      .locator('svg.lucide-server[aria-hidden="true"]'),
  ).toBeVisible();
  await expectSingleFocus(host.getByRole('textbox', { name: 'Display name', exact: true }));
  await page.keyboard.press(focusStep(browserName));
  await expectSingleFocus(host.getByRole('textbox', { name: 'Host address', exact: true }));
  await page.keyboard.press('Escape');
  await expect(host).toBeHidden();
  await expect(add).toBeFocused();

  await page.emulateMedia({ colorScheme: 'dark' });
  await page.setViewportSize({ width: 385, height: 650 });
  await expect(page.locator('html')).toHaveClass(/\bdark\b/);
  const addKeychain = page.getByRole('button', { name: 'Add keychain', exact: true });
  await addKeychain.click();
  const keychain = page.getByRole('dialog', { name: 'Add keychain', exact: true });
  await expect(keychain).not.toHaveAttribute('aria-describedby');
  await expect(keychain.getByText('Save credentials for one or more SSH hosts.')).toHaveCount(0);
  await expect(
    keychain
      .getByRole('heading', { name: 'Add keychain' })
      .locator('svg.lucide-key-round[aria-hidden="true"]'),
  ).toBeVisible();
  await expectSingleFocus(keychain.getByRole('textbox', { name: 'Keychain name' }));
  const type = keychain.getByRole('combobox', { name: 'Credential type' });
  await expect(type).toHaveText('Username and password');
  await page.keyboard.press(focusStep(browserName));
  await expectSingleFocus(type);
  await page.keyboard.press('Space');
  await page.getByRole('option', { name: 'SSH key' }).click();
  await expect(type).toHaveText('SSH key');
  await expect(type).toBeFocused();
  const privateKey = keychain.getByRole('textbox', { name: 'Private key' });
  await privateKey.click();
  await expectSingleFocus(privateKey);
  await page.emulateMedia({ forcedColors: 'active' });
  await expect(privateKey).toHaveCSS('outline-style', 'solid');
});

for (const { language, compact, addMenu, addHost, authentication, savedKey, addKeychain } of [
  {
    language: 'enUS',
    compact: false,
    addMenu: 'Add or transfer hosts',
    addHost: 'Add host',
    authentication: 'Authentication',
    savedKey: 'Saved SSH key',
    addKeychain: 'Add keychain',
  },
  {
    language: 'zhCN',
    compact: true,
    addMenu: '添加或传输主机',
    addHost: '添加主机',
    authentication: '认证方式',
    savedKey: '已保存的 SSH 密钥',
    addKeychain: '添加钥匙串',
  },
]) {
  test(`the inline keychain icon shows its tooltip and restores focus in ${language}`, async ({
    page,
    browserName,
  }) => {
    if (compact) await page.setViewportSize({ width: 420, height: 650 });
    await page.emulateMedia({
      colorScheme: compact ? 'dark' : 'light',
      reducedMotion: compact ? 'reduce' : 'no-preference',
    });
    await page.addInitScript(locale => localStorage.setItem('lang', locale), language);
    await page.addInitScript(installDesktopFixture, {});
    await page.goto('/');
    await page.getByRole('button', { name: addMenu }).click();
    await page.getByRole('menuitem', { name: addHost, exact: true }).click();

    const host = page.getByRole('dialog', { name: addHost, exact: true });
    await host
      .getByRole('button', { name: language === 'zhCN' ? '添加连接' : 'Add connection' })
      .click();
    await page.getByRole('menuitem', { name: /SSH/ }).click();
    await host.getByRole('combobox', { name: authentication }).click();
    await page.getByRole('option', { name: savedKey, exact: true }).click();
    const action = host.getByRole('button', { name: addKeychain, exact: true });
    await expect(action.locator('svg[aria-hidden="true"]')).toBeVisible();
    await expect(action).toHaveText('');
    await expect(action).toHaveCSS('width', '32px');
    await expect(action).toHaveCSS('height', '32px');
    await action.hover();
    const tooltip = page.getByRole('tooltip', { includeHidden: true });
    await expect(tooltip).toHaveText(addKeychain);
    await expect(tooltip).toBeVisible();
    await page.mouse.down();
    await expect.poll(() => pressLayer(action)).toBe('""');
    await page.mouse.up();

    const keychain = page.getByRole('dialog', { name: addKeychain, exact: true });
    await expect(keychain).toBeVisible();
    await expect(keychain.getByRole('combobox')).toHaveText(
      language === 'zhCN' ? 'SSH 密钥' : 'SSH key',
    );
    await page.keyboard.press('Escape');
    await expect(keychain).toBeHidden();
    await expect(action).toBeFocused();
    await page.keyboard.press(focusStep(browserName, true));
    await expect(action).not.toBeFocused();
    await page.keyboard.press(focusStep(browserName));
    await expectSingleFocus(action);
    await expect(tooltip).toHaveText(addKeychain);
    await page.keyboard.press('Enter');
    await expect(keychain).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(action).toBeFocused();
  });
}

test('saving keeps action and cancel bounds stable and handles one request at a time', async ({
  page,
}) => {
  await openHome(page);
  await page.getByRole('button', { name: 'Open details for Example host' }).click();
  const dialog = page.getByRole('dialog', { name: 'Edit host' });
  const save = dialog.getByRole('button', { name: 'Save', exact: true });
  const cancel = dialog.getByRole('button', { name: 'Cancel', exact: true });
  await expect(save).toBeEnabled();
  const originalAction = await save.boundingBox();
  const originalCancel = await cancel.boundingBox();
  const command = 'save_host_record';
  await holdRequest(page, command);
  await save.click();
  const pending = dialog.getByRole('button', { name: 'Saving…', exact: true });
  await expect(pending).toBeDisabled();
  await expect(pending).toHaveAttribute('aria-busy', 'true');
  await expect(dialog.getByRole('status')).toHaveText('Saving…');
  expect(await pending.boundingBox()).toEqual(originalAction);
  expect(await cancel.boundingBox()).toEqual(originalCancel);
  const spinner = pending.locator('svg');
  await expect(spinner).not.toHaveCSS('animation-name', 'none');
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await expect(spinner).toHaveCSS('animation-name', 'none');
  await expect(pending).toHaveAccessibleName('Saving…');
  await expect.poll(() => callCount(page, command)).toBe(1);
  await dialog.locator('#conn-name').dispatchEvent('keydown', { key: 'Enter', bubbles: true });
  expect(await callCount(page, command)).toBe(1);
  await finishRequest(page, command, 'Could not save');
  await expect(dialog.getByRole('alert')).toHaveText('Could not save the changes. Try again.');
  await expect(save).toBeEnabled();
  await save.click();
  await expect(dialog).toBeHidden();
  await expect(page.getByRole('button', { name: 'Open details for Example host' })).toBeFocused();
});

test('keychain validation focuses and identifies the first invalid field', async ({ page }) => {
  await openHome(page);
  await page.getByRole('button', { name: 'Add keychain', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Add keychain' });
  const name = dialog.getByRole('textbox', { name: 'Keychain name' });
  await name.fill('   ');
  const outline = await name.evaluate(el => getComputedStyle(el).outlineColor);
  await name.press('Enter');
  await expect(name).toBeFocused();
  await expect(name).toHaveAttribute('aria-invalid', 'true');
  await expect(name).toHaveAccessibleDescription(await dialog.getByRole('alert').innerText());
  await expectSingleFocus(name);
  await expect(name).not.toHaveCSS('outline-color', outline);
  await name.fill('New keychain');
  await expect(name).not.toHaveAttribute('aria-invalid');
  await name.press('Enter');
  await expect(dialog.getByRole('textbox', { name: 'Username' })).toBeFocused();
});

test('a failed load keeps the banner and action stable through retry', async ({ page }) => {
  await openHome(page, true);
  const notice = page.getByRole('alert');
  const retry = notice.getByRole('button', { name: 'Retry' });
  await expect(retry).toBeEnabled();
  const original = await retry.boundingBox();
  const command = 'list_host_records';
  await holdRequest(page, command);
  await retry.click();
  const pending = notice.getByRole('button', { name: 'Loading…' });
  await expect(pending).toBeDisabled();
  expect(await pending.boundingBox()).toEqual(original);
  await expect.poll(() => callCount(page, command)).toBe(2);
  await finishRequest(page, command);
  await expect(notice).toBeHidden();
  await expect(page.getByText('Example host', { exact: true })).toBeVisible();
});

test('Keychains eases between widths and skips movement under reduced motion', async ({ page }) => {
  await openHome(page);
  const panel = page.getByRole('region', { name: 'Keychains', exact: true });
  const close = page.getByRole('button', { name: 'Close keychains', exact: true });
  const open = page.getByRole('button', { name: 'Keychains', exact: true });
  const hosts = page.getByRole('region', { name: 'Hosts', exact: true });
  const originalWidth = (await hosts.boundingBox())!.width;
  const points = await sampleWidths(close, '#home-hosts');
  await expect(open).toHaveAttribute('aria-expanded', 'false');
  await expect(panel).toBeHidden();
  const fullWidth = (await hosts.boundingBox())!.width;
  expect(fullWidth).toBeGreaterThan(originalWidth);
  expect(points.filter(width => width > originalWidth && width < fullWidth).length).toBeGreaterThan(
    2,
  );

  await page.emulateMedia({ reducedMotion: 'reduce' });
  await open.click();
  await expect(close).toHaveAttribute('aria-expanded', 'true');
  await expect(panel).toBeVisible();
  await expect(page.locator('.home-columns')).toHaveCSS('transition-duration', '0s');
  expect((await hosts.boundingBox())!.width).toBe(originalWidth);
});

test('the sidebar reverses from an intermediate width and keeps compact page height steady', async ({
  page,
}) => {
  await openHome(page);
  const toggle = page.locator('button[aria-controls="app-navigation"]');
  const sidebar = page.locator('.sidebar');
  const initial = (await sidebar.boundingBox())!.width;
  const points = await sampleWidths(toggle, '.sidebar');
  const collapsed = (await sidebar.boundingBox())!.width;
  expect(points.filter(width => width > collapsed && width < initial).length).toBeGreaterThan(2);
  await expect(toggle).toHaveAttribute('aria-expanded', 'false');
  const reversed = await sampleWidths(toggle, '.sidebar', true);
  expect(reversed.some(width => width > collapsed && width < initial)).toBe(true);
  expect(reversed.at(-1)).toBe(collapsed);
  await expect(toggle).toHaveAttribute('aria-expanded', 'false');

  await page.setViewportSize({ width: 385, height: 641 });
  const main = page.getByRole('main');
  const top = (await main.boundingBox())!.y;
  await expect(toggle).toHaveAccessibleName('Show navigation labels');
  await toggle.press('Space');
  await expect(toggle).toHaveAccessibleName('Hide navigation labels');
  await expect(toggle).toHaveAttribute('aria-expanded', 'true');
  expect((await main.boundingBox())!.y).toBe(top);
  await expect(toggle).toBeFocused();
});

test('navigation eases the new destination into view without shifting compact links', async ({
  page,
}) => {
  await page.setViewportSize({ width: 385, height: 650 });
  await openHome(page);
  const links = page.locator('.sidebar a');
  const positions = () =>
    links.evaluateAll(anchors =>
      anchors.map(anchor => {
        const { x, y, width, height } = anchor.getBoundingClientRect();
        return [x, y, width, height];
      }),
    );
  const original = await positions();
  const monitoring = page.getByRole('link', { name: 'Monitoring', exact: true });
  const frames = await monitoring.evaluate(async link => {
    const main = document.querySelector('main')!;
    const body = document.querySelector('.app-main-body')!;
    const bar = document.querySelector<HTMLElement>('.aside-liquid-bar')!;
    const initialX = bar.getBoundingClientRect().left;
    const frames: {
      opacity: number;
      mainOpacity: number;
      barLeft: number;
      barWidth: number;
      barHeight: number;
      barOpacity: number;
      title: string;
    }[] = [];
    link.focus();
    link.click();
    const start = performance.now();
    while (performance.now() - start < 1200) {
      await new Promise(resolve => requestAnimationFrame(resolve));
      if (link.getAttribute('aria-current') !== 'page') continue;
      const rect = bar.getBoundingClientRect();
      const opacity = Number(getComputedStyle(body).opacity);
      const mainOpacity = Number(getComputedStyle(main).opacity);
      frames.push({
        opacity,
        mainOpacity,
        barLeft: rect.left,
        barWidth: rect.width,
        barHeight: rect.height,
        barOpacity: Number(getComputedStyle(bar).opacity),
        title: main.querySelector('h1')?.textContent?.trim() ?? '',
      });
      if (opacity === 1 && !bar.classList.contains('aside-liquid-bar--moving') && frames.length > 1)
        break;
    }
    return { initialX, frames };
  });
  const finalLeft = frames.frames.at(-1)!.barLeft;
  expect(finalLeft).toBeGreaterThan(frames.initialX);
  expect(
    frames.frames.some(frame => frame.barLeft > frames.initialX && frame.barLeft < finalLeft),
  ).toBe(true);
  expect(frames.frames.some(frame => frame.opacity > 0.8 && frame.opacity < 1)).toBe(true);
  expect(
    frames.frames.every(
      frame =>
        frame.mainOpacity === 1 &&
        frame.barOpacity === 1 &&
        frame.barHeight === 2 &&
        frame.barWidth > frame.barHeight &&
        frame.title === 'Monitoring',
    ),
  ).toBe(true);
  expect(frames.frames.at(-1)?.opacity).toBe(1);
  expect(await positions()).toEqual(original);
  await expect(monitoring).toBeFocused();
});

test('navigation leaves settings sections immediate and respects reduced motion', async ({
  page,
}) => {
  await openHome(page);
  const main = page.getByRole('main');
  const body = page.locator('.app-main-body');
  const animationCount = () => body.evaluate(el => el.getAnimations().length);
  await page.getByRole('link', { name: 'Settings', exact: true }).press('Enter');
  await expect(main.getByRole('heading', { name: 'General' })).toBeVisible();
  await expect.poll(animationCount).toBe(0);
  await page.getByRole('link', { name: 'Appearance', exact: true }).press('Enter');
  await expect(main.getByRole('heading', { name: 'Appearance' })).toBeVisible();
  expect(await animationCount()).toBe(0);

  await page.emulateMedia({ reducedMotion: 'reduce' });
  const agents = page.getByRole('link', { name: 'Agents', exact: true });
  await agents.press('Enter');
  await expect(main.getByRole('heading', { name: 'Agents', exact: true })).toBeVisible();
  await expect(agents).toHaveAttribute('aria-current', 'page');
  await expect(agents).toBeFocused();
  expect(await animationCount()).toBe(0);
  await expect(body).toHaveCSS('opacity', '1');
  await expect(page.locator('.aside-liquid-bar')).not.toHaveClass(/aside-liquid-bar--moving/);
  await expect(page.locator('.aside-liquid-bar')).toHaveCSS('transition-duration', '0s');
});

test('enabled clickable controls use pointer cursor on hover and disabled controls do not', async ({
  page,
}) => {
  const expectPointer = async (control: Locator) => {
    await control.hover();
    await expect(control).toHaveCSS('cursor', 'pointer');
  };

  await openHome(page);
  await expect(page.getByRole('heading', { name: 'Hosts', exact: true })).not.toHaveCSS(
    'cursor',
    'pointer',
  );
  await expect(page.getByRole('searchbox')).not.toHaveCSS('cursor', 'pointer');

  const add = page.getByRole('button', { name: 'Add or transfer hosts' });
  await expectPointer(add);
  await expectPointer(page.getByRole('button', { name: 'Add keychain', exact: true }));
  await expectPointer(page.getByRole('button', { name: 'Close keychains', exact: true }));
  await expectPointer(page.getByRole('button', { name: /^Example keychain/ }));

  await add.click();
  const addHostItem = page.getByRole('menuitem', { name: 'Add host' });
  await expectPointer(addHostItem);
  await addHostItem.click();

  const dialog = page.getByRole('dialog', { name: 'Add host', exact: true });
  await dialog.getByRole('button', { name: 'Add connection' }).click();
  await page.getByRole('menuitem', { name: /SSH/ }).click();
  const routeTab = dialog.getByRole('tab', { name: 'Route', exact: true });
  await expectPointer(routeTab);
  await routeTab.click();

  const proxyCheckbox = dialog.getByRole('checkbox', { name: 'System HTTP proxy' });
  await expectPointer(proxyCheckbox);
  await expectPointer(dialog.locator('label', { hasText: 'System HTTP proxy' }));
  await expect(dialog.getByRole('button', { name: 'Add', exact: true })).not.toHaveCSS(
    'cursor',
    'pointer',
  );
  const closeDialog = dialog.getByRole('button', { name: 'Close', exact: true });
  await expectPointer(closeDialog);
  await closeDialog.click();

  const settingsLink = page.getByRole('link', { name: 'Settings', exact: true });
  await expectPointer(settingsLink);
  await settingsLink.click();

  const languageTrigger = page.getByRole('combobox', { name: 'Language' });
  await expectPointer(languageTrigger);
  await languageTrigger.click();
  await expectPointer(page.getByRole('option', { name: 'English' }));
  await page.keyboard.press('Escape');

  const appearanceLink = page.getByRole('link', { name: 'Appearance', exact: true });
  await expectPointer(appearanceLink);
  await appearanceLink.click();
  await expectPointer(page.getByRole('radio', { name: 'Dark', exact: true }));

  const assistantLink = page.getByRole('link', { name: 'Assistant', exact: true });
  await expectPointer(assistantLink);
  await assistantLink.click();
  await expectPointer(page.getByRole('tab', { name: 'Behavior & Permissions', exact: true }));
  const addProvider = page.getByRole('button', { name: 'Add provider' }).first();
  await expectPointer(addProvider);
  await addProvider.click();
  const providerDialog = page.getByRole('dialog');
  await expectPointer(providerDialog.locator('#provider-preset'));
  await providerDialog.getByRole('button', { name: 'Close', exact: true }).click();

  const aboutLink = page.getByRole('link', { name: 'About', exact: true });
  await expectPointer(aboutLink);
  await aboutLink.click();
  await expectPointer(page.getByRole('switch', { name: 'Check for updates at startup' }));
  await expect(page.getByRole('button', { name: 'Check now' })).not.toHaveCSS('cursor', 'pointer');
});

test('keychain type is a single choice and only the visible credential is submitted', async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await openHome(page);
  const opener = page.getByRole('button', { name: 'Add keychain', exact: true });
  await opener.click();
  const dialog = page.getByRole('dialog', { name: 'Add keychain' });
  const name = dialog.getByLabel('Keychain name');
  const type = dialog.getByRole('combobox', { name: 'Credential type' });
  await expect(dialog.getByRole('tablist')).toHaveCount(0);
  await expect(type).toHaveText('Username and password');
  await name.fill('Test credential');
  await dialog.getByLabel('Password', { exact: true }).fill('discarded fixture');
  await type.hover();
  await page.mouse.down();
  await expect.poll(() => pressOpacity(page.locator('#secret-type'))).toBe('1');
  await page.mouse.up();
  const option = page.getByRole('option');
  await expect(option).toHaveText([
    'Username and password',
    'SSH key',
    'Key passphrase',
    'One-time code',
  ]);
  await expect(page.getByRole('option', { selected: true })).toHaveText('Username and password');
  await page.keyboard.press('End');
  await expect(option.last()).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(type).toHaveText('One-time code');
  await expectSingleFocus(type);
  await expect(dialog.locator('#secret-password')).toHaveCount(0);
  await dialog.getByLabel('Base32 setup key').fill('JBSWY3DPEHPK3PXP');
  await type.click();
  await page.getByRole('option', { name: 'Key passphrase' }).click();
  await expect(dialog.locator('#secret-otp-seed')).toHaveCount(0);
  await expect(name).toHaveValue('Test credential');
  const passphrase = dialog.getByLabel('Key passphrase', { exact: true });
  await passphrase.fill('fixture passphrase');
  const save = dialog.getByRole('button', { name: 'Save', exact: true });
  const bounds = await save.boundingBox();
  await holdRequest(page, 'save_keychain');
  await save.click();
  const pending = dialog.getByRole('button', { name: 'Saving…' });
  await expect(pending).toBeDisabled();
  await expect(type).toBeDisabled();
  expect(await pending.boundingBox()).toEqual(bounds);
  await name.evaluate(input => input.closest('form')?.requestSubmit());
  expect(await callCount(page, 'save_keychain')).toBe(1);
  await finishRequest(page, 'save_keychain', 'fixture failure');
  await expect(dialog.getByRole('alert')).toBeVisible();
  await expect(type).toBeEnabled();
  await expect(passphrase).toHaveValue('fixture passphrase');
  await save.click();
  await expect(dialog).toBeHidden();
  await expect(opener).toBeFocused();
  const payload = await page.evaluate(
    () => window.anytermFixture.arguments.find(([command]) => command === 'save_keychain')?.[1],
  );
  expect(payload).toMatchObject({
    keychain: {
      type: 'KEY_PASSPHRASE',
      material: { kind: 'KEY_PASSPHRASE', passphrase: 'fixture passphrase' },
    },
  });
  expect(payload).not.toHaveProperty('keychain.otp');
  expect(payload).not.toHaveProperty('keychain.material.password');
});
