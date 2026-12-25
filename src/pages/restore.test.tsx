// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import { SettingsDialog } from "../components/SettingsDialog";
import { ThemeProvider } from "../components/ThemeProvider";
import { LanguageProvider } from "../lib/i18n";

vi.mock("../lib/api", () => ({
  api: {
    listBackups: vi.fn().mockResolvedValue([{ filename: "backup-test.xlsx", timestamp: "test", size: 12 }]),
    restoreBackup: vi.fn().mockRejectedValue(new Error("synthetic failure")),
  },
}));

afterEach(() => {
  cleanup();
  sessionStorage.clear();
  vi.clearAllMocks();
});

it("shows restore failures and keeps the selected backup available", async () => {
  render(<LanguageProvider><ThemeProvider>
    <SettingsDialog open onOpenChange={vi.fn()} />
  </ThemeProvider></LanguageProvider>);
  fireEvent.click(screen.getByText("Copias de seguridad"));
  fireEvent.click(await screen.findByText("Restaurar"));
  expect((await screen.findByRole("alert")).textContent).toContain("synthetic failure");
  expect(screen.getByText("test")).toBeTruthy();
});
