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

test("sem nenhuma casa: a aba Casa pergunta qual sistema e abre o formulário", async ({ page }) => {
  await page.goto(`${PREVIEW}?open=casa&ha=setup`);
  await expect(page.locator('.nav-item[data-tab="casa"]')).toHaveClass(/active/);
  const choices = page.locator(".casa-choice");
  await expect(choices).toHaveCount(2);
  await expect(page.locator('[data-system="tuya"]')).toContainText("Smart Life / Tuya");
  await expect(page.locator('[data-system="ha"]')).toContainText("Home Assistant");

  await page.locator('[data-system="ha"]').getByRole("button", { name: "Configurar" }).click();
  await expect(page.locator(".main .tt-card", { hasText: "Home Assistant (casa inteligente)" })).toBeVisible();
  await page.getByRole("button", { name: "‹ Escolher outro sistema" }).click();

  await page.locator('[data-system="tuya"]').getByRole("button", { name: "Configurar" }).click();
  const card = page.locator(".tuya-card");
  await expect(card.getByPlaceholder("Access ID / Client ID")).toBeVisible();
  await expect(card.locator("select")).toHaveValue("us");
  await card.getByPlaceholder("Access ID / Client ID").fill("abcdefghij1234567890");
  await card.getByRole("button", { name: "Conectar" }).click();
  await expect(card).toContainText("Cole o Access ID e o Access Secret");
  // What was typed survives the redraw.
  await expect(card.getByPlaceholder("Access ID / Client ID")).toHaveValue("abcdefghij1234567890");
});

test("só Smart Life: tomadas com consumo, e onde adicionar o Home Assistant", async ({ page }) => {
  await page.goto(`${PREVIEW}?open=casa&ha=setup&tuya=on`);
  await expect(page.locator(".page-sub")).toHaveText("Smart Life");
  await expect(page.locator(".ha-group .meet-sec-title")).toHaveText(["Smart Life"]);
  await expect(page.locator('[data-entity="tuya:p1:switch_1"]')).toContainText("Ligado · 35,2 W");
  await expect(page.locator(".main")).toContainText("Para adicionar o Home Assistant, vá em Ajustes");
  const lamp = page.locator('[data-entity="tuya:b1:switch_led"]');
  await lamp.locator(".ha-tile-main").click();
  await expect(lamp).toHaveClass(/\bon\b/);
});

test("os dois sistemas: aparelhos juntos na mesma aba", async ({ page }) => {
  await page.goto(`${PREVIEW}?open=casa&tuya=on`);
  await expect(page.locator(".page-sub")).toHaveText("Casa da Ana · Home Assistant + Smart Life");
  await expect(page.locator(".ha-group .meet-sec-title")).toContainText(["Smart Life"]);
  await expect(page.locator('[data-entity="light.sala_teto"]')).toBeVisible();
  await expect(page.locator(".main")).not.toContainText("Para adicionar");
});

test("Ajustes tem o cartão do Smart Life ao lado do Home Assistant", async ({ page }) => {
  await page.goto(`${PREVIEW}?open=settings&tuya=on`);
  const card = page.locator(".tuya-card");
  await expect(card).toContainText("Conectado · 4 aparelhos · Américas (oeste)");
  await expect(card.getByRole("button", { name: "Desconectar" })).toBeVisible();
});

test("sem Home Assistant: o cartão de conectar também fica em Ajustes", async ({ page }) => {
  await page.goto(`${PREVIEW}?open=settings&ha=setup`);
  await expect(page.locator('.nav-item[data-tab="settings"]')).toHaveClass(/active/);
  const card = page.locator(".tt-card", { hasText: "Home Assistant (casa inteligente)" });
  await expect(card.getByPlaceholder("Endereço, ex.: http://homeassistant.local:8123")).toBeVisible();
  await card.getByRole("button", { name: "Conectar" }).click();
  await expect(card).toContainText("Cole o token");
});
