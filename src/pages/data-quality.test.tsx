// @vitest-environment jsdom
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { LanguageProvider } from "../lib/i18n";
import { AnalyticsPage } from "./Analytics";
import { DashboardPage } from "./Dashboard";

vi.mock("../lib/api", () => ({
  api: {
    listCategories: vi.fn().mockResolvedValue([]),
    getAnalytics: vi.fn(async () => ({
      summary: {
        balance: 30, count: 1, expense_total: 0, income_total: 30, necessary_ratio: 0,
        avg_daily_expense: 0,
        avg_daily_balance: 0,
        avg_monthly_balance: 0,
        avg_monthly_expense: 0, max_expense: 0,
      },
      monthly: [], categories: [], year_comparison: [], years: [2026],
      necessary_split: { necessary: 0, discretionary: 0, unknown: 0 },
      invalid_date_count: 2,
    })),
  },
}));

vi.mock("recharts", async (importOriginal) => ({
  ...(await importOriginal<typeof import("recharts")>()),
  ResponsiveContainer: () => null,
}));

afterEach(() => {
  cleanup();
  sessionStorage.clear();
  vi.clearAllMocks();
});

it.each([DashboardPage, AnalyticsPage])("shows workbook exclusions %#", async (Page) => {
  render(<LanguageProvider><Page /></LanguageProvider>);
  expect(await screen.findByText(/fecha no válida: 2/)).toBeTruthy();
});
