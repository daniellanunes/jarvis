// Casa (Home Assistant): the tab with the devices and the card in Ajustes.

import { expect, openTab, PREVIEW, test } from "./fixtures";

test("a aba Casa mostra os cômodos, favoritos e sensores", async ({ page }) => {
  await openTab(page, "casa");
  await expect(page.locator(".page-sub")).toContainText("Casa da Ana");
  const titles = page.locator(".ha-group .meet-sec-title");
  await expect(titles).toHaveText(["Cozinha", "Entrada", "Quarto", "Sala", "Sem cômodo", "Sensores"]);
  await expect(page.locator('[data-entity="light.sala_teto"]')).toContainText("Ligada, 70%");
  await expect(page.locator('[data-entity="climate.quarto"]')).toContainText("Resfriando, 23°, ambiente 26,5°");
  await expect(page.locator('[data-entity="sensor.temp_sala"]')).toContainText("24,6 °C");
});

test("tocar liga e desliga; tranca e portão só por voz", async ({ page }) => {
  await openTab(page, "casa");
  const lamp = page.locator('[data-entity="light.sala_abajur"]');
  await expect(lamp).not.toHaveClass(/\bon\b/);
  await lamp.locator(".ha-tile-main").click();
  await expect(lamp).toHaveClass(/\bon\b/);
  await expect(lamp).toContainText("Ligada, 80%");
  await lamp.locator(".ha-tile-main").click();
  await expect(lamp).toContainText("Desligada");

  await page.locator('[data-entity="cover.garagem"] .ha-tile-main').click();
  await expect(page.getByText("Por segurança, isso só por voz (com Permitir).")).toBeVisible();
  await expect(page.locator('[data-entity="cover.garagem"]')).toContainText("Fechada");
});

test("favoritar põe o dispositivo no topo e a busca filtra", async ({ page }) => {
  await openTab(page, "casa");
  await page.locator('[data-entity="scene.cinema"] .ha-star').click();
  await expect(page.locator(".ha-group").first().locator(".meet-sec-title")).toHaveText("Favoritos");
  await expect(page.locator(".ha-group").first()).toContainText("Cena cinema");
  await page.getByPlaceholder("Procurar dispositivo ou cômodo").fill("quarto");
  await expect(page.locator(".ha-tile")).toHaveCount(2);
  await expect(page.getByPlaceholder("Procurar dispositivo ou cômodo")).toBeFocused();
});

test("sem Home Assistant: sem aba Casa e o cartão de conectar em Ajustes", async ({ page }) => {
  await page.goto(`${PREVIEW}?open=settings&ha=setup`);
  await expect(page.locator('.nav-item[data-tab="settings"]')).toHaveClass(/active/);
  await expect(page.locator('.nav-item[data-tab="casa"]')).toHaveCount(0);
  const card = page.locator(".tt-card", { hasText: "Home Assistant (casa inteligente)" });
  await card.scrollIntoViewIfNeeded();
  await expect(card.getByPlaceholder("Endereço, ex.: http://homeassistant.local:8123")).toBeVisible();
  await card.getByRole("button", { name: "Conectar" }).click();
  await expect(card).toContainText("Cole o token");
});
