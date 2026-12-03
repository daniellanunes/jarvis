// Microsoft 365: the connection card in Ajustes (personal or work accounts).

import { expect, PREVIEW, test } from "./fixtures";

const CARD = "Microsoft 365 (Outlook, calendário, To Do, OneDrive)";

test("conectar pede o ID do aplicativo e mostra o tipo de conta", async ({ page }) => {
  await page.goto(`${PREVIEW}?open=settings`);
  const card = page.locator(".tt-card", { hasText: CARD });
  await card.scrollIntoViewIfNeeded();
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
  await card.scrollIntoViewIfNeeded();
  await expect(card).toContainText("Conectado como Ana Souza (ana@outlook.com)");
  await expect(card).toContainText("Conta pessoal");
});
