(async () => {
  if (window.anytermUpdaterSmoke) return;
  window.anytermUpdaterSmoke = true;
  const invoke = window.__TAURI_INTERNALS__.invoke;
  const report = (message, done = false) => invoke('smoke_report', { message, done });
  const sleep = delay => new Promise(resolve => setTimeout(resolve, delay));
  const wait = async selector => {
    for (let attempt = 0; attempt < 600; attempt++) {
      const element = document.querySelector(selector);
      if (element) return element;
      await sleep(100);
    }
    throw new Error('Timed out waiting for ' + selector);
  };
  try {
    const version = await invoke('plugin:app|version');
    await report('Launched ' + version);
    (await wait('a[href="/settings"]')).click();
    (await wait('a[href="/settings?section=about"]')).click();
    const toggle = await wait('[aria-labelledby=updates-heading][role=switch]');
    if (version === '1.0.1') {
      if (toggle.getAttribute('aria-checked') !== 'true')
        throw new Error('Opt-in did not survive the upgrade');
      await wait('.check-row [role=status] span:not(.sr-only)');
      return report('Verified installed version 1.0.1', true);
    }
    if (version !== '1.0.0' || toggle.getAttribute('aria-checked') !== 'false') {
      throw new Error('Unexpected initial version or update preference');
    }
    await sleep(800);
    await report('Update checks disabled on launch');
    (await wait('[aria-labelledby=updates-diagnostics][role=switch]')).click();
    toggle.click();
    const notes = await wait('.update-detail .notes');
    if (!notes.textContent.includes('Signed native update smoke test'))
      throw new Error('Missing changelog');
    await report('Reviewed changelog for 1.0.1');
    const button = '.update-detail .check-row button';
    (await wait(button)).click();
    await wait('.updates [role=alert]');
    if ((await invoke('plugin:app|version')) !== '1.0.0')
      throw new Error('Corrupted package was installed');
    await report('Rejected corrupted package');
    (await wait(button)).click();
    if (!navigator.userAgent.includes('Windows')) {
      const restart = await wait('.update-detail.check-row button');
      await report('Installed signed package');
      restart.click();
    }
  } catch (error) {
    await report('FAIL ' + error.message, true);
  }
})();
