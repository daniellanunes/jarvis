// Ajustes → IA & Voz → Contas: lists that close, use and limits per account,
// and Claude through Claude Code.

import type { Page } from "@playwright/test";
import { expect, PREVIEW, test } from "./fixtures";

async function openSettings(page: Page, extra = "") {
  await page.goto(`${PREVIEW}?open=settings${extra}`);
  const nav = page.locator('.nav-item[data-tab="settings"]');
  await nav.waitFor();
  if (!/active/.test((await nav.getAttribute("class")) ?? "")) await nav.click();
  await expect(nav).toHaveClass(/active/);
}

test("as contas começam fechadas e a setinha mostra o uso de cada uma", async ({ page }) => {
  await openSettings(page);
  const groq = page.locator(".provider-card", { hasText: "Groq" }).filter({ has: page.locator('[data-toggle="groq"]') });
  await expect(groq.locator(".account-row")).toHaveCount(0);
  await expect(groq).toContainText("Hoje: 23 pedidos · 41 mil tokens");

  await groq.locator('[data-toggle="groq"]').click();
  await expect(groq.locator('[data-toggle="groq"]')).toHaveAttribute("aria-expanded", "true");
  const usage = groq.locator('[data-usage="a2"]');
  await expect(usage).toContainText("Pedidos por dia: 14.377 de 14.400 restantes");
  await expect(usage.locator(".usage-bar.low")).toHaveCount(1); // 500 of 6.000 tokens per minute

  // Remembered after a reload.
  await page.reload();
  const nav = page.locator('.nav-item[data-tab="settings"]');
  await nav.waitFor();
  if (!/active/.test((await nav.getAttribute("class")) ?? "")) await nav.click();
  await expect(page.locator('[data-usage="a2"]')).toBeVisible();
  await page.locator('[data-toggle="groq"]').click();
  await expect(page.locator('[data-usage="a2"]')).toHaveCount(0);
});

test("Gemini avisa que o Google não informa o que resta, e Verificar atualiza", async ({ page }) => {
  await openSettings(page, "&quota=out");
  await page.locator('[data-toggle="gemini"]').click();
  const active = page.locator('[data-usage="a1"]');
  await expect(active).toContainText("Cota do dia do Google acabou — volta");
  await expect(active).toContainText("O Google não informa quanto da cota resta");
  const other = page.locator('[data-usage="a3"]');
  await expect(other).toContainText("Ainda não usada hoje");
  await page.locator('[data-check="a3"]').click();
  await expect(other).toContainText("Hoje: 1 pedido · 9 tokens");
});

test("Claude entra pelo Claude Code, sem chave de API", async ({ page }) => {
  await openSettings(page);
  const claude = page.locator(".provider-card", { hasText: "Claude (Anthropic)" });
  await expect(claude.getByRole("button", { name: "Entrar com Claude Code" })).toBeVisible();

  await openSettings(page, "&claude=on");
  const logged = page.locator(".provider-card", { hasText: "Claude (Anthropic)" });
  await expect(logged).toContainText("Claude Code: ana@exemplo.com · plano pro");
  await logged.locator('[data-toggle="claude"]').click();
  await expect(logged.locator(".claude-cli-row")).toContainText("sem chave de API");
});
