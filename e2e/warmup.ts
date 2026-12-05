// Before the tests: load the preview once so Vite compiles every module.
// On a cold server the first page takes seconds to draw, and the tests that
// happened to run first timed out waiting for the notch.

import { chromium, type FullConfig } from "@playwright/test";

export default async function warmup(config: FullConfig) {
  const use = config.projects[0]?.use ?? {};
  const browser = await chromium.launch({ channel: (use.channel as string | undefined) ?? "chrome" });
  try {
    const page = await browser.newPage();
    await page.goto(`${use.baseURL ?? "http://localhost:1420"}/dev/notch-preview.html?open=settings`, { timeout: 120_000 });
    await page.locator('.nav-item[data-tab="settings"]').waitFor({ timeout: 120_000 });
  } finally {
    await browser.close();
  }
}
