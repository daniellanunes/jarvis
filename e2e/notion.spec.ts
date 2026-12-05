// Notion: the tab (pages, reader, tasks, note) and the card in Ajustes.

import type { Page } from "@playwright/test";
import { expect, PREVIEW, test } from "./fixtures";

const CARD = "Notion (páginas, anotações e tarefas)";

/** Opens the notch on a tab (the preview's own ?open= click can come before a cold load ends). */
async function openTab(page: Page, tab: string, extra = "") {
  await page.goto(`${PREVIEW}?open=${tab}${extra}`);
  const nav = page.locator(`.nav-item[data-tab="${tab}"]`);
  await nav.waitFor();
  if (!/active/.test((await nav.getAttribute("class")) ?? "")) await nav.click();
  await expect(nav).toHaveClass(/active/);
}

test("a aba Notion sem conexão mostra como conectar", async ({ page }) => {
  await openTab(page, "notion");
  const card = page.locator(".main .tt-card", { hasText: CARD });
  await expect(card).toBeVisible();
  await expect(card).toContainText("Nova integração");

  await card.getByPlaceholder(/Token da integração/).fill("curto");
  await card.getByRole("button", { name: "Conectar" }).click();
  await expect(card).toContainText("Cole o token da integração");

  await card.getByPlaceholder(/Token da integração/).fill("ntn_1234567890abcdefghijklmn");
  await card.getByRole("button", { name: "Conectar" }).click();
  await expect(page.locator(".page-sub")).toHaveText("Notion da Ana");
});

test("páginas: lista, leitor e busca", async ({ page }) => {
  await openTab(page, "notion", "&notion=on");
  await expect(page.locator(".page-sub")).toHaveText("Notion da Ana");
  const ideias = page.locator('[data-notion-page="pg-ideias"]');
  await expect(ideias).toContainText("Ideias do Jarvis");
  await expect(ideias).toContainText("há 2 h");
  await expect(page.locator('[data-notion-page="ds-tarefas"]')).toContainText("Banco de dados");

  await ideias.click();
  await expect(page.locator(".nt-title")).toHaveText("💡 Ideias do Jarvis");
  await expect(page.locator(".nt-h1")).toHaveText("Ideias do Jarvis");
  await expect(page.locator(".nt-body")).toContainText("Coisas para a próxima versão:");
  await expect(page.locator(".nt-todo.done")).toContainText("Smart Life");
  await expect(page.locator(".nt-quote")).toHaveText("Lançar antes do Natal.");
  await expect(page.getByRole("button", { name: "Abrir no Notion" })).toBeVisible();
  await page.getByRole("button", { name: "‹ Páginas" }).click();

  const search = page.getByPlaceholder(/Procurar pelo título/);
  await search.fill("viagem");
  await search.press("Enter");
  await expect(page.locator("[data-notion-page]")).toHaveCount(1);
  await expect(page.locator("[data-notion-page]")).toContainText("Viagem de fim de ano");
});

test("tarefas: atrasada, adicionar e concluir", async ({ page }) => {
  await openTab(page, "notion", "&notion=on");
  await page.locator('[data-section="tasks"]').click();
  await expect(page.locator("[data-notion-task]")).toHaveCount(2);
  await expect(page.locator('[data-notion-task="t1"]')).toContainText("Gravar o vídeo do Reels");

  await page.getByPlaceholder("Nova tarefa").fill("Comprar café");
  await page.getByRole("button", { name: "Adicionar" }).click();
  await expect(page.locator(".ms-task", { hasText: "Comprar café" })).toBeVisible();

  await page.locator('[data-notion-task="t2"] .ms-check').click();
  await expect(page.locator('[data-notion-task="t2"]')).toHaveCount(0);
});

test("nova anotação vira página no Notion", async ({ page }) => {
  await openTab(page, "notion", "&notion=on");
  await page.locator('[data-section="note"]').click();
  await page.locator(".notion-note").getByPlaceholder("Título", { exact: true }).fill("Reunião com o cliente");
  await page.getByPlaceholder(/Escreva aqui/).fill("- Mandar proposta");
  await page.getByRole("button", { name: "Salvar no Notion" }).click();
  await expect(page.getByText("Página “Reunião com o cliente” criada no Notion.")).toBeVisible();
  await expect(page.locator(".notion-note").getByPlaceholder("Título", { exact: true })).toHaveValue("");
});

test("sem banco de tarefas escolhido, manda para Ajustes", async ({ page }) => {
  await openTab(page, "notion", "&notion=on&notion-blank=1");
  await page.locator('[data-section="tasks"]').click();
  await page.getByRole("button", { name: "Escolher em Ajustes" }).click();
  await expect(page.locator(".notion-card")).toBeVisible();
});

test("Ajustes: conectado, com onde guardar cada coisa", async ({ page }) => {
  await openTab(page, "settings", "&notion=on");
  const card = page.locator(".notion-card");
  await expect(card).toContainText("Conectado · Notion da Ana");
  await expect(card.locator('[data-notion="jarvisNotionNotes"]')).toHaveValue("page:pg-ideias");
  const tasks = card.locator('[data-notion="jarvisNotionTasks"]');
  await expect(tasks).toHaveValue("ds-tarefas");
  await expect(tasks.locator("option")).toHaveCount(2); // "nenhum" + the one database
  await expect(card.locator('[data-notion="jarvisNotionMeetings"]')).toHaveValue("page:pg-reunioes");

  await card.locator('[data-notion="jarvisNotionMeetings"]').selectOption("");
  await expect(card.locator('[data-notion="jarvisNotionMeetings"]')).toHaveValue("");
});
