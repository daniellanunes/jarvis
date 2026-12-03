// Trello: the board as on Trello (lists side by side, cards, adding a card).

import { expect, openTab, test } from "./fixtures";

test("o quadro mostra as listas com os cartões", async ({ page }) => {
  await openTab(page, "trello");
  await expect(page.locator(".tr-board")).toBeVisible();
  const names = page.locator(".tr-list .tr-list-name");
  await expect(names).toContainText(["A fazer", "Fazendo", "Concluído"]);
  for (const list of await page.locator(".tr-list").filter({ hasText: /A fazer|Fazendo/ }).all()) {
    expect(await list.locator(".tr-card-name").count()).toBeGreaterThan(0);
  }
});

test("adicionar um cartão abre o campo e envia", async ({ page }) => {
  await openTab(page, "trello");
  const first = page.locator(".tr-list").first();
  await first.locator(".tr-add").click();
  const input = first.locator(".tr-composer-input");
  await expect(input).toBeFocused();
  await input.fill("Revisar o contrato");
  await first.locator(".tr-composer").getByRole("button").first().click();
  // The composer stays open for the next card, empty, as on Trello.
  await expect(first.locator(".tr-composer-input")).toHaveValue("");
  await expect(page.locator(".tr-msg")).toHaveCount(0);
});
