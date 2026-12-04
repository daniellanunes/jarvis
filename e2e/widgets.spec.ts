// The notch's widgets: labelled meters on top, all inside the tab on the side.

import { expect, PREVIEW, test } from "./fixtures";

test("os medidores dizem o que são e mostram o nível", async ({ page }) => {
  await page.goto(`${PREVIEW}?widgets`);
  const meters = page.locator(".nw-meter");
  await expect(meters.locator(".nw-meter-k")).toHaveText(["CPU", "RAM", "GPU", "SSD"]);
  await expect(meters.first().locator(".nw-meter-v")).toHaveText(/^\d+$/);
  // A high reading turns amber or red.
  await expect(page.locator('.nw-meter[data-level="warm"], .nw-meter[data-level="hot"]').first()).toBeVisible();
  await expect(page.locator(".nw-rain svg")).toBeVisible();
});

for (const edge of ["left", "right"]) {
  test(`na lateral ${edge === "left" ? "esquerda" : "direita"}, os widgets ficam dentro da aba`, async ({ page }) => {
    await page.goto(`${PREVIEW}?widgets&edge=${edge}`);
    const pill = page.locator(".notch-pill");
    await expect(page.locator(".nw-meter").first()).toBeVisible();
    const tab = (await pill.boundingBox())!;
    for (const sel of [".nw-weather", ".nw-net", ".nw-meter", ".notch-clock"]) {
      for (const el of await page.locator(sel).all()) {
        if (!(await el.isVisible())) continue;
        const b = (await el.boundingBox())!;
        expect(b.x, sel).toBeGreaterThanOrEqual(tab.x - 0.5);
        expect(b.x + b.width, sel).toBeLessThanOrEqual(tab.x + tab.width + 0.5);
      }
    }
    // The tip opens beside the tab, toward the screen.
    await page.locator(".nw-meter").first().hover();
    const tip = (await page.locator(".notch-tip.show").boundingBox())!;
    if (edge === "right") expect(tip.x + tip.width).toBeLessThanOrEqual(tab.x);
    else expect(tip.x).toBeGreaterThanOrEqual(tab.x + tab.width);
  });
}
