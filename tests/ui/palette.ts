import { type Page } from '@playwright/test';

export const paletteTrigger = (page: Page) => page.locator('#command-palette-trigger');
export const chooseCommand = async (page: Page, name: string | RegExp, touch = false) => {
  const trigger = paletteTrigger(page);
  if (touch) await trigger.tap();
  else await trigger.click();
  const option = page.locator('#command-palette-results').getByRole('option', { name });
  if (touch) await option.tap();
  else await option.click();
};
