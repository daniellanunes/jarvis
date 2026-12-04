// The mascot: big in Início, the same one across redraws, posed on empty pages.

import { expect, openTab, test } from "./fixtures";

test("Início mostra o mascote grande ao lado da saudação", async ({ page }) => {
  await openTab(page, "home");
  const hero = page.locator(".home-head-row .home-hero canvas");
  await expect(hero).toBeVisible();
  const box = await hero.boundingBox();
  expect(box!.width).toBeGreaterThan(80);
  await expect(page.locator(".home-head-text .page-title")).toContainText(/Bom dia|Boa tarde|Boa noite/);
});

test("o mascote é o mesmo depois de redesenhar a tela (a animação não corta)", async ({ page }) => {
  await openTab(page, "home");
  await page.evaluate(() => {
    (window as any).__hero = document.querySelector(".home-hero canvas");
    (window as any).__side = document.querySelector(".nav-list")?.closest(".sidebar, aside, nav")?.querySelector("canvas") ?? null;
  });
  await page.locator('.nav-item[data-tab="agenda"]').click();
  await page.locator('.nav-item[data-tab="home"]').click();
  await expect(page.locator(".home-hero canvas")).toBeVisible();
  const same = await page.evaluate(() => document.querySelector(".home-hero canvas") === (window as any).__hero);
  expect(same).toBe(true);
});

test("página vazia ganha o mascote numa pose", async ({ page }) => {
  await openTab(page, "home");
  // The sample data has no conversation yet: the activity list is empty.
  const empty = page.locator(".empty-mascot", { hasText: "Nenhuma conversa ainda" });
  await expect(empty).toBeVisible();
  await expect(empty.locator("canvas")).toHaveCount(1);
});

test("trocar de página tem a transição curta", async ({ page }) => {
  await openTab(page, "home");
  await page.locator('.nav-item[data-tab="trello"]').click();
  await expect(page.locator("main.main")).toHaveClass(/page-in/);
});
