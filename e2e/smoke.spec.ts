// Every screen opens, in dark and light, without the page logging an error.

import { expect, openTab, PREVIEW, test } from "./fixtures";

test("o notch compacto carrega", async ({ page }) => {
  await page.goto(PREVIEW);
  await expect(page.locator(".notch-pill")).toBeVisible();
});

for (const scheme of ["dark", "light"]) {
  test(`todas as abas abrem (${scheme})`, async ({ page }) => {
    await openTab(page, "home", `scheme=${scheme}`);
    const tabs = await page.locator(".nav-item[data-tab]").evaluateAll((els) => els.map((e) => e.getAttribute("data-tab")!));
    expect(tabs.length).toBeGreaterThan(8);
    for (const tab of tabs) {
      await page.locator(`.nav-item[data-tab="${tab}"]`).click();
      await expect(page.locator(`.nav-item[data-tab="${tab}"]`), tab).toHaveClass(/active/);
      await expect(page.locator(".main"), tab).not.toBeEmpty();
    }
  });
}

test("as seções de Ajustes abrem", async ({ page }) => {
  await openTab(page, "settings");
  for (const label of ["Notch", "Mascote", "IA & Voz"]) {
    await page.getByRole("button", { name: label, exact: true }).click();
    await expect(page.getByRole("button", { name: label, exact: true })).toHaveClass(/on/);
    await expect(page.locator(".main")).not.toBeEmpty();
  }
});

test("Ajustes → Sobre mostra quem desenvolveu o Jarvis", async ({ page }) => {
  await openTab(page, "settings");
  const card = page.locator(".credits-card");
  await expect(card).toContainText("Desenvolvido por daniellanunes");
  await expect(card).toContainText("Baseado no Coucou, de Louis Raille");
  await expect(card.getByRole("button", { name: "GitHub" })).toHaveAttribute("title", "https://github.com/daniellanunes");
});
