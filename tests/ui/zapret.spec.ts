import { expect, test, type Page } from "@playwright/test";

/** Открыть стенд, собрать ошибки консоли (как в app.spec.ts). */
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

async function goTools(page: Page) {
  await page.getByRole("tab", { name: "Инструменты" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Инструменты" })).toBeVisible({ timeout: 15_000 });
}

test("Windows: выбор папки, стратегия, включение и выключение", async ({ page }) => {
  const errors = await open(page, "still&platform=win");
  await goTools(page);

  const card = page.locator("section", { hasText: "Обход блокировок" });
  await expect(card).toBeVisible();
  await card.getByRole("button", { name: "Выбрать папку" }).click();

  // После выбора папки видны стратегия и кнопка включения.
  await expect(card.getByText("zapret-discord-youtube", { exact: true })).toBeVisible();
  await expect(card.getByRole("button", { name: /general\.bat/ })).toBeVisible();
  await expect(card.getByRole("button", { name: "Включить" })).toBeVisible();

  // Стратегия меняется через список.
  await card.getByRole("button", { name: /general\.bat/ }).click();
  await card.getByRole("option", { name: "general (ALT).bat" }).click();
  await expect(card.getByRole("button", { name: /general \(ALT\)\.bat/ })).toBeVisible();

  // Запуск: статус «Работает», кнопка становится «Выключить».
  await card.getByRole("button", { name: "Включить" }).click();
  await expect(card.getByText("Работает")).toBeVisible();
  await card.getByRole("button", { name: "Выключить" }).click();
  await expect(card.getByRole("button", { name: "Включить" })).toBeVisible();
  await expect(card.getByText("Работает")).toHaveCount(0);
  await page.screenshot({ path: "test-results/zapret-tools.png", fullPage: true });
  expect(errors).toEqual([]);
});

test("Windows: неподходящая папка показана текстом", async ({ page }) => {
  const errors = await open(page, "still&platform=win&zapretbad");
  await goTools(page);
  const card = page.locator("section", { hasText: "Обход блокировок" });
  await card.getByRole("button", { name: "Выбрать папку" }).click();
  await expect(card.getByText(/В папке нет bin\\winws2\.exe/)).toBeVisible();
  expect(errors).toEqual([]);
});

test("macOS: ZapretMac не найден - ссылка на скачивание и проверка снова", async ({ page }) => {
  const errors = await open(page, "still");
  await goTools(page);
  const card = page.locator("section", { hasText: "Обход блокировок" });
  await expect(card).toBeVisible();
  await expect(card.getByText(/ZapretMac не найден/)).toBeVisible();
  await expect(card.getByRole("button", { name: "Скачать ZapretMac" })).toBeVisible();
  await card.getByRole("button", { name: "Проверить снова" }).click();
  await expect(card.getByRole("button", { name: "Скачать ZapretMac" })).toBeVisible();
  expect(errors).toEqual([]);
});

test("macOS: ZapretMac найден - стратегия, включение и выключение", async ({ page }) => {
  const errors = await open(page, "still&zapretmac");
  await goTools(page);
  const card = page.locator("section", { hasText: "Обход блокировок" });
  await expect(card.getByRole("button", { name: "general (SIMPLE FAKE)" })).toBeVisible();
  // Папки на macOS нет - только стратегия и кнопки.
  await expect(card.getByText("Папка")).toHaveCount(0);
  await expect(card.getByText(/Первый запуск установит ZapretMac/)).toBeVisible();

  await card.getByRole("button", { name: "general (SIMPLE FAKE)" }).click();
  await card.getByRole("option", { name: "general (ALT)" }).click();
  await expect(card.getByRole("button", { name: "general (ALT)" })).toBeVisible();

  await card.getByRole("button", { name: "Включить" }).click();
  await expect(card.getByText("Работает")).toBeVisible();
  await card.getByRole("button", { name: "Выключить" }).click();
  await expect(card.getByRole("button", { name: "Включить" })).toBeVisible();
  await expect(card.getByText("Работает")).toHaveCount(0);
  await page.screenshot({ path: "test-results/zapret-mac.png", fullPage: true });
  expect(errors).toEqual([]);
});

test("Linux: карточки обхода нет", async ({ page }) => {
  const errors = await open(page, "still&platform=linux");
  await goTools(page);
  await expect(page.getByText("Обход блокировок")).toHaveCount(0);
  expect(errors).toEqual([]);
});
