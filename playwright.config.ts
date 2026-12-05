// Interface tests: the real notch, in Chrome (or Edge), on the preview page
// with the fake bridge and sample data (dev/notch-preview.ts). No browser is
// downloaded: the one installed on the PC is used.
//
//   npm run test:ui                     → Chrome
//   $env:PW_CHANNEL="msedge"; npm run test:ui → Edge

import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: "e2e",
  timeout: 30_000,
  expect: { timeout: 5_000 },
  fullyParallel: true,
  retries: process.env.CI ? 1 : 0,
  reporter: [["list"], ["html", { open: "never", outputFolder: "target/playwright-report" }]],
  outputDir: "target/playwright-results",
  // Compiles the preview once before the tests (see e2e/warmup.ts).
  globalSetup: "./e2e/warmup.ts",
  use: {
    baseURL: "http://localhost:1420",
    channel: process.env.PW_CHANNEL ?? "chrome",
    viewport: { width: 1280, height: 800 },
    locale: "pt-BR",
    timezoneId: "America/Sao_Paulo",
    trace: "retain-on-failure",
    screenshot: "only-on-failure",
  },
  webServer: {
    command: "npx vite --port 1420 --strictPort",
    url: "http://localhost:1420/dev/notch-preview.html",
    reuseExistingServer: true,
    timeout: 60_000,
  },
});
