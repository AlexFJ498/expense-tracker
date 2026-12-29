// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import Summary from "./MonthlyReview";

afterEach(cleanup);
const button = (name: RegExp) => screen.getByRole("button", { name });
const rows = () => within(screen.getByRole("table", { name: /movimientos/i })).getAllByRole("row").slice(1);

it("starts on the last complete month and never projects December", () => {
  render(<Summary />);
  expect(screen.getAllByText(/noviembre 2026/i).length).toBeGreaterThan(0);
  expect(screen.getByText(/43,4/)).toBeTruthy();
  expect(rows()).toHaveLength(5);
  fireEvent.click(button(/mes siguiente/i));
  expect(screen.getByText(/incompleto.*7 dic/i)).toBeTruthy();
  expect(screen.getByText("Sin datos")).toBeTruthy();
  expect(screen.queryByText(/más|menos/)).toBeNull();
  fireEvent.click(button(/datos diarios/i));
  expect(within(screen.getByRole("table", { name: /gasto acumulado/i })).getAllByRole("row")).toHaveLength(8);
});

it("keeps the active period when navigating with a collapsed sidebar", () => {
  render(<Summary />);
  fireEvent.click(button(/contraer menú/i));
  fireEvent.click(button(/^movimientos$/i));
  expect(rows()).toHaveLength(32);
  fireEvent.click(button(/mes siguiente/i));
  expect(rows()).toHaveLength(3);
  fireEvent.click(button(/expandir menú/i));
  fireEvent.click(within(screen.getByRole("navigation")).getByRole("button", { name: "Resumen" }));
  expect(screen.getByText(/incompleto.*7 dic/i)).toBeTruthy();
});

it("distinguishes all restaurant visits from the three highlighted visits", () => {
  render(<Summary />);
  fireEvent.click(button(/Restaurantes/));
  expect(rows()).toHaveLength(9);
  fireEvent.click(button(/ver movimientos/i));
  expect(rows().map(row => row.children[1].textContent)).toEqual(["Casa Norte", "La Plaza", "Pizzería Olivo"]);
  fireEvent.click(button(/quitar filtro/i));
  expect(rows()).toHaveLength(5);
});

it("removes financial values, including the graph and its table, across navigation", () => {
  const { container } = render(<Summary />);
  fireEvent.click(button(/datos diarios/i));
  fireEvent.click(button(/ocultar importes/i));
  expect(container.innerHTML).not.toMatch(/€|43,4|138550|<polyline|<polygon/);
  fireEvent.click(button(/mes anterior/i));
  expect(container.textContent).not.toContain("€");
  fireEvent.click(button(/mostrar importes/i));
  expect(container.textContent).toContain("999,50");
});
