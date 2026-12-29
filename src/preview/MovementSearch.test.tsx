// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen, within } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import Summary from "./MonthlyReview";

afterEach(cleanup);
const button = (name: RegExp) => screen.getByRole("button", { name });
const search = () => screen.getByRole("searchbox", { name: "Buscar comercio" });
const query = (value: string) => fireEvent.change(search(), { target: { value } });
const category = () => screen.getByRole("combobox", { name: "Categoría" });
const merchants = () => within(screen.getByRole("table", { name: "Movimientos" }))
  .getAllByRole("row").slice(1).map(row => row.children[1].textContent);

it("intersects normalized merchant and category, then clears without leaving the register", () => {
  render(<Summary />);
  fireEvent.click(button(/ver todos/i));
  query("  cAfE rIo ");
  expect(merchants()).toEqual(["Café Río", "Café Río"]);
  expect(screen.getByRole("status").textContent).toContain("2 de 32");
  fireEvent.change(category(), { target: { value: "income" } });
  expect(screen.getByText(/sin resultados/i)).toBeTruthy();
  query("");
  expect(merchants()).toEqual(["Nómina"]);
  fireEvent.click(button(/limpiar filtros/i));
  expect(document.activeElement).toBe(search());
  expect(merchants()).toHaveLength(32);
});

it("keeps the three exact visits separate from register searches when navigating back", () => {
  const view = render(<Summary />);
  fireEvent.click(button(/ver movimientos/i));
  query("pizzeria");
  expect(merchants()).toEqual(["Pizzería Olivo"]);
  expect(screen.getByRole("status").textContent).toContain("1 de 3");
  fireEvent.click(button(/ocultar importes/i));
  fireEvent.click(button(/^movimientos$/i));
  query("mercadona");
  expect(merchants()).toHaveLength(3);
  fireEvent.click(within(screen.getByRole("navigation")).getByRole("button", { name: "Resumen" }));
  expect(merchants()).toEqual(["Pizzería Olivo"]);
  expect(view.container.innerHTML).not.toContain("€");
  fireEvent.click(button(/limpiar filtros/i));
  expect(merchants()).toEqual(["Casa Norte", "La Plaza", "Pizzería Olivo"]);
  fireEvent.click(button(/^movimientos$/i));
  expect(merchants()).toHaveLength(3);
  fireEvent.click(button(/mes siguiente/i));
  expect(screen.getByText(/incompleto.*7 dic/i)).toBeTruthy();
  expect(screen.getByRole("status").textContent).toContain("3 de 3");
  expect((search() as HTMLInputElement).value).toBe("");
});

it("clears search within the active category without widening to the month", () => {
  render(<Summary />);
  fireEvent.click(button(/Restaurantes/));
  query("metro");
  expect(screen.getByRole("status").textContent).toContain("0 de 9");
  fireEvent.click(button(/limpiar filtros/i));
  expect(merchants()).toHaveLength(9);
  fireEvent.click(button(/quitar filtro/i));
  expect(merchants()).toHaveLength(5);
  expect(screen.queryByRole("searchbox")).toBeNull();
});

it("restores both scroll positions when switching between views in the same period", () => {
  const page = document.documentElement;
  Object.defineProperty(document, "scrollingElement", { value: page, configurable: true });
  try {
    render(<Summary />);
    page.scrollTop = 320;
    fireEvent.click(button(/ver todos/i));
    expect(page.scrollTop).toBe(0);
    page.scrollTop = 560;
    fireEvent.click(button(/volver al resumen/i));
    expect(page.scrollTop).toBe(320);
    fireEvent.click(button(/^movimientos$/i));
    expect(page.scrollTop).toBe(560);
  } finally {
    Reflect.deleteProperty(document, "scrollingElement");
    page.scrollTop = 0;
  }
});
