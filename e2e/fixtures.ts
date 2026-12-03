// What every interface test shares: the preview page opened on a tab, and
// the page's errors collected (a test fails if the page logged any).

import { test as base, expect, type Page } from "@playwright/test";

export const PREVIEW = "/dev/notch-preview.html";

/** Opens the panel on `tab` (with extra preview parameters) and waits for it. */
export async function openTab(page: Page, tab: string, extra = ""): Promise<void> {
  await page.goto(`${PREVIEW}?open=${tab}${extra ? `&${extra}` : ""}`);
  await expect(page.locator(`.nav-item[data-tab="${tab}"]`)).toHaveClass(/active/);
}

export const test = base.extend<{ errors: string[] }>({
  errors: [
    async ({ page }, use) => {
      const errors: string[] = [];
      page.on("pageerror", (e) => errors.push(`pageerror: ${e.message}`));
      page.on("console", (m) => {
        if (m.type() === "error") errors.push(`console: ${m.text()}`);
      });
      // The address of a failed request (the console only says "404").
      page.on("response", (r) => {
        if (r.status() >= 400) errors.push(`HTTP ${r.status()}: ${new URL(r.url()).pathname}`);
      });
      await use(errors);
      expect(errors, "the page logged errors").toEqual([]);
    },
    { auto: true },
  ],
});

export { expect };
