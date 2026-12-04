// The notch's place (top or the side of the monitor) and the panel over a photo.

import { expect, PREVIEW, test } from "./fixtures";

test("escolher a lateral em Ajustes muda o notch de lugar", async ({ page }) => {
  await page.goto(`${PREVIEW}?open=settings`);
  await page.getByRole("button", { name: "Notch", exact: true }).click();
  await expect(page.locator('[data-edge="top"]')).toHaveClass(/selected/);
  await page.locator('[data-edge="right"]').click();
  await expect(page.locator('[data-edge="right"]')).toHaveClass(/selected/);
  await expect(page.locator("html")).toHaveClass(/edge-right/);
});

test("na lateral, o notch fechado é uma aba fina na borda", async ({ page }) => {
  await page.goto(`${PREVIEW}?edge=right`);
  const pill = page.locator(".notch-pill");
  await expect(pill).toBeVisible();
  const box = (await pill.boundingBox())!;
  const vw = page.viewportSize()!.width;
  expect(box.width).toBeLessThan(60);
  expect(box.height).toBeGreaterThan(box.width);
  expect(Math.round(box.x + box.width)).toBe(vw);
});

test("o painel aberto ocupa a janela (que cresce com o monitor)", async ({ page }) => {
  await page.goto(`${PREVIEW}?open=home`);
  await expect(page.locator('.nav-item[data-tab="home"]')).toHaveClass(/active/);
  await expect(page.locator(".notch-panel")).not.toHaveClass(/opening/);
  const panel = (await page.locator(".notch-panel").boundingBox())!;
  const vp = page.viewportSize()!;
  expect(Math.round(panel.width)).toBe(vp.width - 40);
  expect(Math.round(panel.height)).toBe(vp.height - 28);
});

test("com foto de fundo, os cabeçalhos da Agenda não viram faixas sólidas", async ({ page }) => {
  await page.goto(`${PREVIEW}?open=agenda&bg=wallpaper`);
  const day = page.locator(".ag-day").first();
  await expect(day).toBeVisible();
  const bg = await day.evaluate((el) => getComputedStyle(el).backgroundColor);
  // A translucent tint (alpha < 1), not the solid panel colour.
  expect(bg).toMatch(/rgba?\(.*,\s*0?\.\d+\)|color\(srgb .* \/ 0?\.\d+\)|oklab|color-mix/);
});

for (const [edge, status] of [["right", "thinking"], ["left", "executing"]]) {
  test(`na lateral (${edge}), a barra de status (${status}) fica em uma linha presa à borda`, async ({ page }) => {
    await page.goto(`${PREVIEW}?edge=${edge}&status=${status}`);
    const bar = page.locator(".notch-voice-bar");
    await expect(bar).toBeVisible();
    await expect(bar.locator(".notch-pill-title")).toHaveText(status === "thinking" ? "Jarvis está analisando o resultado…" : "Abrindo o Spotify");
    const b = (await bar.boundingBox())!;
    expect(b.height, "one row, not a stack").toBeLessThan(80);
    // Mascot and text side by side, not one above the other.
    const mascot = (await bar.locator(".notch-mochi-slot").boundingBox())!;
    const text = (await bar.locator(".notch-pill-title").boundingBox())!;
    expect(Math.abs(mascot.y + mascot.height / 2 - (text.y + text.height / 2))).toBeLessThan(16);
    // Hanging from its edge, the mascot on that side.
    const vw = page.viewportSize()!.width;
    if (edge === "right") {
      expect(Math.round(b.x + b.width)).toBe(vw);
      expect(mascot.x).toBeGreaterThan(text.x);
    } else {
      expect(Math.round(b.x)).toBe(0);
      expect(mascot.x).toBeLessThan(text.x);
    }
  });
}
