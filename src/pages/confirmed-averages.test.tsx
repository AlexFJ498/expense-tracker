// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { api } from "../lib/api";
import { LanguageProvider } from "../lib/i18n";
import { AnalyticsPage } from "./Analytics";
import { DashboardPage } from "./Dashboard";

vi.mock("../lib/api", () => ({
  api: {
    listCategories: vi.fn().mockResolvedValue([]),
    getAnalytics: vi.fn(async (filter) => ({
      summary: {
        balance: 30, count: 1, expense_total: 0, income_total: 30, necessary_ratio: 0,
        avg_daily_expense: filter.coverage_confirmed ? 0 : null,
        avg_daily_balance: filter.coverage_confirmed ? 1 : null,
        avg_monthly_balance: filter.coverage_confirmed ? 30 : null,
        avg_monthly_expense: filter.coverage_confirmed ? 0 : null, max_expense: 0,
      },
      monthly: [], categories: [], year_comparison: [], years: [2026],
      necessary_split: { necessary: 0, discretionary: 0 },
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

it.each([DashboardPage, AnalyticsPage])("shows unavailable means %#", async (Page) => {
  render(<LanguageProvider><Page /></LanguageProvider>);
  expect(await screen.findAllByText("—")).toHaveLength(Page === AnalyticsPage ? 4 : 1);
});

it("confirms only the current range and never persists confirmation", async () => {
  const range = { date_from: "2026-04-01", date_to: "2026-04-30" };
  sessionStorage.setItem("movements-filter", JSON.stringify(range));
  const { container } = render(<LanguageProvider><AnalyticsPage /></LanguageProvider>);
  fireEvent.click(await screen.findByLabelText(/Confirmo/));
  await waitFor(() => expect(api.getAnalytics).toHaveBeenLastCalledWith({
    ...range, coverage_confirmed: true,
  }));
  expect(JSON.parse(sessionStorage.getItem("movements-filter")!)).toEqual(range);
  await screen.findByLabelText(/Confirmo/);
  expect(screen.getAllByText(/^0,00\s*€$/)).toHaveLength(3);
  expect(screen.queryByText("—")).toBeNull();
  fireEvent.change(container.querySelector('input[type="date"]')!, { target: { value: "2026-04-02" } });
  expect((await screen.findByLabelText(/Confirmo/)) as HTMLInputElement).toHaveProperty("checked", false);
});
