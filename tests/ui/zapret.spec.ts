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

test("Windows: одна кнопка ставит zapret, стратегия, подбор и выключение", async ({ page }) => {
  const errors = await open(page, "still&platform=win");
  await goTools(page);

  const card = page.locator("section", { hasText: "Обход блокировок" });
  await expect(card.getByRole("button", { name: "Установить и включить" })).toBeVisible();
  // Установка и запуск одним нажатием: появляются папка, стратегия и статус.
  await card.getByRole("button", { name: "Установить и включить" }).click();
  await expect(card.getByText("Работает")).toBeVisible();
  await expect(card.getByText("zapret-discord-youtube-2.0.0", { exact: true })).toBeVisible();
  await expect(card.getByRole("button", { name: /general\.bat/ })).toBeVisible();

  // Стратегия меняется через список.
  await card.getByRole("button", { name: /general\.bat/ }).click();
  await card.getByRole("option", { name: "general (ALT).bat" }).click();
  await expect(card.getByRole("button", { name: /general \(ALT\)\.bat/ })).toBeVisible();

  // Подбор стратегии кнопкой: в списке появляется выбранная тестом ALT11.
  await card.getByRole("button", { name: "Подобрать стратегию" }).click();
  await expect(card.getByRole("button", { name: "general (ALT11).bat" })).toBeVisible();

  // Выключение и повторное включение - уже установленного.
  await card.getByRole("button", { name: "Выключить" }).click();
  await expect(card.getByRole("button", { name: "Включить" })).toBeVisible();
  await expect(card.getByText("Работает")).toHaveCount(0);
  await card.getByRole("button", { name: "Включить" }).click();
  await expect(card.getByText("Работает")).toBeVisible();
  await page.screenshot({ path: "test-results/zapret-tools.png", fullPage: true });
  expect(errors).toEqual([]);
});

test("Windows: отказ прав показан текстом ошибки", async ({ page }) => {
  const errors = await open(page, "still&platform=win&zapretfail");
  await goTools(page);
  const card = page.locator("section", { hasText: "Обход блокировок" });
  await card.getByRole("button", { name: "Установить и включить" }).click();
  await expect(card.getByText("Запрос прав администратора отклонён.")).toBeVisible();
  await expect(card.getByText("Работает")).toHaveCount(0);
  expect(errors).toEqual([]);
});

test("macOS: одна кнопка ставит ZapretMac и включает обход", async ({ page }) => {
  const errors = await open(page, "still");
  await goTools(page);
  const card = page.locator("section", { hasText: "Обход блокировок" });
  await expect(card.getByText(/Clod Helper сам скачает его с GitHub/)).toBeVisible();
  await expect(card.getByRole("button", { name: "Установить и включить" })).toBeVisible();

  await card.getByRole("button", { name: "Установить и включить" }).click();
  await expect(card.getByText("Работает")).toBeVisible();
  await expect(card.getByRole("button", { name: "general (SIMPLE FAKE)" })).toBeVisible();
  // Папки на macOS нет - только стратегия и кнопки.
  await expect(card.getByText("Папка")).toHaveCount(0);

  await card.getByRole("button", { name: "Выключить" }).click();
  await expect(card.getByRole("button", { name: "Включить" })).toBeVisible();
  await expect(card.getByText("Работает")).toHaveCount(0);
  await page.screenshot({ path: "test-results/zapret-mac.png", fullPage: true });
  expect(errors).toEqual([]);
});

test("macOS: установленный ZapretMac - выбор стратегии и переключение", async ({ page }) => {
  const errors = await open(page, "still&zapretmac");
  await goTools(page);
  const card = page.locator("section", { hasText: "Обход блокировок" });
  await expect(card.getByRole("button", { name: "general (SIMPLE FAKE)" })).toBeVisible();
  await expect(card.getByText(/Первый запуск установит ZapretMac/)).toBeVisible();

  await card.getByRole("button", { name: "general (SIMPLE FAKE)" }).click();
  await card.getByRole("option", { name: "general (ALT)" }).click();
  await expect(card.getByRole("button", { name: "general (ALT)" })).toBeVisible();

  await card.getByRole("button", { name: "Включить" }).click();
  await expect(card.getByText("Работает")).toBeVisible();
  await card.getByRole("button", { name: "Выключить" }).click();
  await expect(card.getByRole("button", { name: "Включить" })).toBeVisible();
  expect(errors).toEqual([]);
});

test("macOS: кнопка «Подобрать стратегию» перебирает и выбирает ALT11", async ({ page }) => {
  const errors = await open(page, "still&zapretmac&pickslow");
  await goTools(page);
  const card = page.locator("section", { hasText: "Обход блокировок" });
  await expect(card.getByRole("button", { name: "general (SIMPLE FAKE)" })).toBeVisible();

  await card.getByRole("button", { name: "Подобрать стратегию" }).click();
  await expect(card.getByText("Подбираю…")).toBeVisible();
  // Пока идёт тест, шаг виден в подсказке.
  await expect(card.getByText(/Подбор стратегии: Стратегия 1\/2/)).toBeVisible();
  // После теста выбрана лучшая стратегия из отчёта.
  await expect(card.getByRole("button", { name: "general (ALT11)" })).toBeVisible({ timeout: 10_000 });
  await expect(card.getByText("Подбираю…")).toHaveCount(0);
  await expect(card.getByText("Работает")).toHaveCount(0);
  expect(errors).toEqual([]);
});

test("macOS: подбор не нашёл стратегию - ошибка текстом", async ({ page }) => {
  const errors = await open(page, "still&zapretmac&zapretpickfail");
  await goTools(page);
  const card = page.locator("section", { hasText: "Обход блокировок" });
  await card.getByRole("button", { name: "Подобрать стратегию" }).click();
  await expect(card.getByText("Ни одна стратегия не прошла проверки: YouTube и Discord не открылись.")).toBeVisible();
  await expect(card.getByRole("button", { name: "Подобрать стратегию" })).toBeVisible();
  expect(errors).toEqual([]);
});

test("Linux: карточки обхода нет", async ({ page }) => {
  const errors = await open(page, "still&platform=linux");
  await goTools(page);
  await expect(page.getByText("Обход блокировок")).toHaveCount(0);
  expect(errors).toEqual([]);
});
