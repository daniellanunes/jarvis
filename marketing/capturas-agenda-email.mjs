// Screenshots of the app preview (fictional data) for the "agenda e e-mail"
// video: the content area of each tab, at 2×, into marketing/out/agenda-email/.
//
//   npx vite            (the preview on :1420)
//   node marketing/capturas-agenda-email.mjs

import { chromium } from "playwright";
import { mkdirSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const OUT = join(dirname(fileURLToPath(import.meta.url)), "out", "agenda-email");
mkdirSync(OUT, { recursive: true });
const BASE = "http://localhost:1420/dev/notch-preview.html?shot=1&";

const SHOTS = [
  { name: "agenda-conectar", q: "open=agenda&calendar=setup" },
  { name: "agenda-semana", q: "open=agenda" },
  { name: "agenda-mes", q: "open=agenda", click: "Mês" },
  { name: "agenda-ano", q: "open=agenda", click: "Ano" },
  { name: "email-caixa", q: "open=mail" },
  { name: "email-aberto", q: "open=mail", open: true },
  { name: "microsoft", q: "open=microsoft&ms=on" },
];

const browser = await chromium.launch({ channel: "chrome" });
const page = await browser.newPage({ viewport: { width: 1100, height: 760 }, deviceScaleFactor: 2 });
for (const s of SHOTS) {
  await page.goto(BASE + s.q);
  await page.waitForSelector(`.nav-item.active, .nav-item[aria-current]`, { timeout: 60_000 }).catch(() => {});
  await page.waitForTimeout(1800);
  if (s.click) {
    await page.locator("main button", { hasText: new RegExp(`^${s.click}$`) }).first().click();
    await page.waitForTimeout(700);
  }
  if (s.open) {
    await page.locator("main").getByText("Proposta do projeto").first().click();
    await page.waitForTimeout(900);
  }
  await page.locator(".notch-panel main").first().screenshot({ path: join(OUT, `${s.name}.png`) });
  console.log("ok", s.name);
}
await browser.close();
