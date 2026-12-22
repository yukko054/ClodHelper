import { expect, test, type Page } from "@playwright/test";

async function open(page: Page, query = "still") {
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("console", (m) => m.type() === "error" && errors.push(m.text()));
  await page.setViewportSize({ width: 700, height: 580 });
  await page.goto(`/mock.html?${query}`);
  await expect(page.getByText("Мост активен").first()).toBeVisible({ timeout: 20_000 });
  await page.evaluate(() => document.fonts.ready);
  return errors;
}

test("инструменты: свой прокси на сервере - команда установки и копирование", async ({ page }) => {
  const errors = await open(page);
  await page.getByRole("tab", { name: "Инструменты" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Инструменты" })).toBeVisible({ timeout: 15_000 });
  const card = page.locator("section", { hasText: "Свой прокси на сервере" });
  await expect(card).toBeVisible();
  await expect(card.getByText(/raw\.githubusercontent\.com\/yukko054\/ClodHelper\/main\/server\/install\.sh/)).toBeVisible();
  await expect(card.getByRole("button", { name: "Скопировать" })).toBeVisible();
  await expect(card.getByText(/Relab VPN string \(HTTP\)/)).toBeVisible();
  expect(errors).toEqual([]);
});
