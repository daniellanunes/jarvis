// Reuniões: the options, the review of a meeting's tasks and sending them to Trello.

import { expect, openTab, test } from "./fixtures";

test("a lista mostra a reunião esperando revisão", async ({ page }) => {
  await openTab(page, "meetings");
  const row = page.locator(".meet-row", { hasText: "Planejamento do app Aluga" });
  await expect(row).toContainText("3 tarefas para revisar");
  await expect(page.locator(".meet-row", { hasText: "Alinhamento com o cliente" })).toContainText("Não terminou");
});

test("mais opções: quadro, lista, formato e quais tarefas", async ({ page }) => {
  await openTab(page, "meetings");
  await page.getByRole("button", { name: "Mais opções" }).click();
  const opts = page.locator(".meet-opts");
  await expect(opts).toBeVisible();
  await expect(opts.locator("select").first()).toContainText("Projeto Aluga");
  await expect(opts.locator("select").nth(1)).toContainText("A fazer");
  await opts.getByRole("button", { name: "Só o que eu falei" }).click();
  await expect(opts.getByRole("button", { name: "Só o que eu falei" })).toHaveClass(/on/);
  await opts.getByRole("button", { name: "Um cartão da reunião" }).click();
  await expect(opts.getByRole("button", { name: "Um cartão da reunião" })).toHaveClass(/on/);
  // The quick chips above hide while the panel (which has them too) is open.
  await expect(page.getByRole("button", { name: "Tarefas de todos" })).toHaveCount(0);
});

test("revisar as tarefas e mandar ao Trello", async ({ page }) => {
  await openTab(page, "meetings");
  await page.locator(".meet-row", { hasText: "Planejamento do app Aluga" }).click();
  const tasks = page.locator(".meet-task");
  await expect(tasks).toHaveCount(4);
  await expect(page.getByText("Confira antes de mandar ao Trello")).toBeVisible();
  // The one already on Trello is not editable; a left-out one is struck through.
  await expect(tasks.nth(0).locator(".meet-task-input")).toHaveCount(0);
  await expect(tasks.nth(3)).toHaveClass(/skipped/);
  const send = page.getByRole("button", { name: /^Mandar \d+ ao Trello$/ });
  await expect(send).toHaveText("Mandar 2 ao Trello");

  // Leave one out and edit another.
  await tasks.nth(2).locator(".meet-task-box").click();
  await expect(tasks.nth(2)).toHaveClass(/skipped/);
  await expect(send).toHaveText("Mandar 1 ao Trello");
  await tasks.nth(1).locator(".meet-task-input").fill("Escrever os testes da API de reservas e de pagamentos");
  await expect(page.getByRole("button", { name: "Salvar alterações" })).toBeVisible();

  await send.click();
  await expect(page.locator(".meet-tasks").getByRole("button", { name: "Trello", exact: true })).toHaveCount(2);
  await expect(tasks.nth(1)).toContainText("Escrever os testes da API de reservas e de pagamentos");
  await expect(page.getByRole("button", { name: /^Mandar \d+ ao Trello$/ })).toHaveCount(0);
  await expect(page.getByText("Confira antes de mandar ao Trello")).toHaveCount(0);
});

test("a transcrição mostra quem falou e a versão original", async ({ page }) => {
  await openTab(page, "meetings");
  await page.locator(".meet-row", { hasText: "Planejamento do app Aluga" }).click();
  await page.getByRole("button", { name: "Mostrar" }).click();
  const text = page.locator(".meet-transcript");
  await expect(text).toContainText("[00:00] Você: Bom dia");
  await expect(text).toContainText("[00:05] Outros:");
  await expect(text).toContainText("login");
  await page.getByRole("button", { name: "Ver original (sem correção)" }).click();
  await expect(text).toContainText("logim");
  await page.getByRole("button", { name: "Ver corrigida" }).click();
  await expect(text).not.toContainText("logim");
});

test("uma reunião que falhou oferece tentar de novo", async ({ page }) => {
  await openTab(page, "meetings");
  await page.locator(".meet-row", { hasText: "Alinhamento com o cliente" }).click();
  await expect(page.locator(".meet-error")).toContainText("limite de uso");
  await expect(page.getByRole("button", { name: "Tentar de novo" })).toBeVisible();
});
