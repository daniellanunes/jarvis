// Microsoft 365: the connection card in Ajustes (personal or work accounts).

import { expect, PREVIEW, test } from "./fixtures";

const CARD = "Microsoft 365 (Outlook, calendário, To Do, OneDrive)";

test("conectar pede o ID do aplicativo e mostra o tipo de conta", async ({ page }) => {
  await page.goto(`${PREVIEW}?open=settings`);
  const card = page.locator(".tt-card", { hasText: CARD });
  await expect(card).toContainText("conta pessoal (Outlook.com, Hotmail) e de trabalho ou escola");
  const connect = card.getByRole("button", { name: "Conectar conta Microsoft" });

  await connect.click();
  await expect(card).toContainText("Cole o ID do aplicativo");
  await card.getByPlaceholder(/ID do aplicativo/).fill("meu-app");
  await connect.click();
  await expect(card).toContainText("Cole o ID do aplicativo");

  await card.getByPlaceholder(/ID do aplicativo/).fill("1b9a2c3d-4e5f-6789-abcd-ef0123456789");
  await connect.click();
  await expect(card).toContainText("Conectado como Ana Souza (ana@empresa.com)");
  await expect(card).toContainText("Conta de trabalho ou escola");
  await expect(card.getByRole("button", { name: "Desconectar" })).toBeVisible();
});

test("conta pessoal já conectada", async ({ page }) => {
  await page.goto(`${PREVIEW}?open=settings&ms=on`);
  const card = page.locator(".tt-card", { hasText: CARD });
  await expect(card).toContainText("Conectado como Ana Souza (ana@outlook.com)");
  await expect(card).toContainText("Conta pessoal");
});

test("a aba Microsoft 365 sem conta mostra como conectar", async ({ page }) => {
  await page.goto(`${PREVIEW}?open=microsoft`);
  await expect(page.locator('.nav-item[data-tab="microsoft"]')).toHaveClass(/active/);
  await expect(page.locator(".main .tt-card", { hasText: CARD })).toBeVisible();
});

test("a aba Microsoft 365: e-mail, calendário, To Do e OneDrive", async ({ page }) => {
  await page.goto(`${PREVIEW}?open=microsoft&ms=on`);
  await expect(page.locator(".page-sub")).toContainText("Ana Souza · ana@outlook.com — Conta pessoal");

  // E-mail: list, unread mark, open and back, search.
  const first = page.locator('[data-mail="m1"]');
  await expect(first).toHaveClass(/unread/);
  await first.click();
  await expect(page.locator(".ms-read-body")).toContainText("Segue a proposta");
  await expect(page.getByRole("button", { name: "Abrir no Outlook" })).toBeVisible();
  await page.getByRole("button", { name: "‹ E-mails" }).click();
  await expect(first).not.toHaveClass(/unread/);
  await page.getByPlaceholder(/Buscar no Outlook/).fill("fatura");
  await page.getByPlaceholder(/Buscar no Outlook/).press("Enter");
  await expect(page.locator(".ms-row")).toHaveCount(1);

  // Calendário: grouped by day.
  await page.getByRole("button", { name: "Calendário", exact: true }).click();
  await expect(page.locator(".ms-day").first().locator(".meet-sec-title")).toHaveText("Hoje");
  await expect(page.locator(".ms-event").first()).toContainText("09:30–09:45");
  await expect(page.locator(".ms-event", { hasText: "Entrega da proposta" })).toContainText("Dia todo");

  // To Do: late task in red, add, complete.
  await page.getByRole("button", { name: "To Do", exact: true }).click();
  await expect(page.locator('[data-task="t1"] .ms-row-preview')).toHaveClass(/late/);
  await page.getByPlaceholder("Nova tarefa").fill("Ligar para o contador");
  await page.getByRole("button", { name: "Adicionar" }).click();
  await expect(page.locator(".ms-task", { hasText: "Ligar para o contador" })).toBeVisible();
  await page.locator('[data-task="t3"] .ms-check').click();
  await expect(page.locator('[data-task="t3"]')).toHaveCount(0);

  // OneDrive: recent files, search.
  await page.getByRole("button", { name: "OneDrive", exact: true }).click();
  await expect(page.locator(".ms-row")).toHaveCount(3);
  await expect(page.locator(".ms-row", { hasText: "Proposta Aluga.docx" })).toContainText("1,2 MB");
  await page.getByPlaceholder(/Procurar no OneDrive/).fill("custos");
  await page.getByPlaceholder(/Procurar no OneDrive/).press("Enter");
  await expect(page.locator(".ms-row")).toHaveCount(1);
});
