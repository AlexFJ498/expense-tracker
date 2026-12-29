// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, expect, it, vi } from "vitest";
import Summary from "./MonthlyReview";

const key = "expense-tracker:summary-demo:display:v1";
const button = (name: string) => screen.getByRole("button", { name });
const display = () => document.querySelector<HTMLElement>(".preview-display")!;
const shortcut = (key: string) => fireEvent.keyDown(document, { ctrlKey: true, key });

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  localStorage.removeItem(key);
});

it("keeps appearance, density and zoom across visits without exposing hidden amounts", async () => {
  const { unmount } = render(<Summary />);
  expect(display().dataset).toMatchObject({ theme: "dark", density: "compact", zoom: "100" });
  fireEvent.click(button("Ocultar importes"));
  fireEvent.click(button("Contraer menú"));
  const trigger = button("Ajustes");
  fireEvent.click(trigger);
  expect(screen.getByRole("dialog", { name: "Visualización" })).toBeTruthy();
  fireEvent.click(button("Claro"));
  expect(display().dataset.theme).toBe("light");
  fireEvent.click(button("Sistema"));
  fireEvent.click(button("Cómoda"));
  fireEvent.click(button("Aumentar zoom"));
  fireEvent.keyDown(document, { key: "Escape" });
  await waitFor(() => expect(document.activeElement).toBe(trigger));
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(document.body.textContent).not.toContain("€");
  unmount();
  render(<Summary />);
  expect(display().dataset).toMatchObject({ theme: "system", density: "comfortable", zoom: "110" });
});

it("bounds shortcuts, resets only zoom and leaves text entry alone", () => {
  localStorage.setItem(key, JSON.stringify({ theme: "light", zoom: 195, density: "other" }));
  render(<><Summary /><input /><textarea /><div contentEditable /></>);
  expect(display().dataset).toMatchObject({ theme: "light", density: "compact", zoom: "100" });
  for (const field of document.querySelectorAll("input, textarea, [contenteditable]")) {
    expect(fireEvent.keyDown(field, { key: "+", ctrlKey: true })).toBe(true);
  }
  expect(fireEvent.keyDown(document, { key: "=", metaKey: true })).toBe(false);
  expect(display().dataset.zoom).toBe("110");
  for (let i = 0; i < 10; i++) shortcut("+");
  expect(display().dataset.zoom).toBe("200");
  for (let i = 0; i < 16; i++) shortcut("-");
  expect(display().dataset.zoom).toBe("50");
  shortcut("0");
  expect(display().dataset).toMatchObject({ theme: "light", zoom: "100" });
});

it("survives malformed or blocked storage without accessing other preference keys", () => {
  localStorage.setItem(key, "{");
  const read = vi.spyOn(Storage.prototype, "getItem");
  const write = vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => { throw Error(); });
  render(<Summary />).unmount();
  read.mockImplementation(() => { throw Error(); });
  render(<Summary />);
  shortcut("-");
  expect(display().dataset.zoom).toBe("90");
  expect(read.mock.calls.map(([id]) => id)).toEqual([key, key]);
  expect(write.mock.calls.map(([id]) => id)).toEqual([key]);
});
