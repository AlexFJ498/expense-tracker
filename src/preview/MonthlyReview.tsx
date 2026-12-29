import { useEffect, useRef, useState } from "react";
import {
  ArrowLeftRight, ArrowRight, BarChart3, BusFront, ChevronLeft, ChevronRight, Eye,
  EyeOff, Home, PanelLeftClose, PanelLeftOpen, ShoppingCart, Table2, Tag, Utensils, Wallet, X,
} from "lucide-react";
import { formatEuro } from "../lib/utils";
import data from "./summary.json";
import { DisplayTrigger, PreviewDisplay } from "./Display";

type Month = typeof data.months[number];
const labels: Record<string, string> = {
  groceries: "Supermercado", transport: "Transporte", restaurants: "Restaurantes",
  other: "Otros gastos", income: "Ingresos",
};
const icons: Record<string, typeof Tag> = {
  groceries: ShoppingCart, transport: BusFront, restaurants: Utensils, income: Wallet,
};
const money = (cents: number) => formatEuro(cents / 100).replace(/(\d)(\d{3}),/, "$1.$2,").replace("-", "−");
const short = (cents: number) => money(cents).replace(",00", "");
const date = (iso: string) => new Date(iso + "T12:00:00");
const day = (iso: string) => date(iso).toLocaleDateString("es", { day: "numeric", month: "short" });
const period = (m: Month) => date(m.through).toLocaleDateString("es", { month: "long", year: "numeric" }).replace(" de ", " ");

function Spending({ month, prior }: { month: Month; prior?: Month }) {
  const [table, showTable] = useState(false);
  const end = date(month.through);
  const days = new Date(end.getFullYear(), end.getMonth() + 1, 0).getDate();
  const totalDays = Math.max(days, prior?.cumulative.length ?? 0);
  const step = month.expense < 10000 ? 2000 : 20000;
  const ceiling = Math.max(step, Math.ceil(Math.max(month.expense, prior?.expense ?? 0) / step) * step);
  const x = (n: number) => (n - 1) / (totalDays - 1) * 100;
  const y = (cents: number) => 100 - cents / ceiling * 100;
  const points = (m: Month) => m.cumulative.map((amount, i) => x(i + 1) + "," + y(amount)).join(" ");
  const last = x(month.cumulative.length);
  return <section className="spending">
    <div className="line"><h2>Gasto acumulado</h2>
      <button aria-label={table ? "Ver gráfico" : "Datos diarios"} onClick={() => showTable(!table)}>
        {table ? <BarChart3 /> : <Table2 />}
      </button>
    </div>
    {table ? <div className="daily" tabIndex={0}>
      <table aria-label="Gasto acumulado">
        <thead><tr><th>Día</th><th>{period(month)}</th>{prior && <th>{period(prior)}</th>}</tr></thead>
        <tbody>{Array.from({ length: Math.max(month.cumulative.length, prior?.cumulative.length ?? 0) }, (_, i) =>
          <tr key={i}><td>{i + 1}</td><td>{month.cumulative[i] == null ? "—" : money(month.cumulative[i])}</td>
            {prior && <td>{prior.cumulative[i] == null ? "—" : money(prior.cumulative[i])}</td>}</tr>)}</tbody>
      </table>
    </div> : <>
      <div className="plot" aria-hidden="true">
        {Array.from({ length: ceiling / step + 1 }, (_, i) =>
          <div className="gridline" key={i} style={{ top: y(i * step) + "%" }}><span>{short(i * step)}</span></div>)}
        {[1, 5, 10, 15, 20, 25, totalDays].map(n =>
          <span className="tick" key={n} style={{ left: x(n) + "%" }}>{n}</span>)}
        <svg viewBox="0 0 100 100" preserveAspectRatio="none">
          <defs><linearGradient id="wash" x1="0" x2="0" y1="0" y2="1">
            <stop stopColor="currentColor" stopOpacity=".36" /><stop offset="1" stopColor="currentColor" stopOpacity=".02" />
          </linearGradient></defs>
          <polygon fill="url(#wash)" points={`0,100 ${points(month)} ${last},100`} />
          {prior && <polyline strokeDasharray="5 4" stroke="var(--muted)" points={points(prior)} />}
          <polyline stroke="currentColor" strokeWidth="3" points={points(month)} />
        </svg>
        {!month.complete && <span className="uncovered" style={{ left: last + "%" }}>Sin datos</span>}
        <span className="tip" style={{ left: last + "%", top: y(month.expense) + "%" }}>{money(month.expense)}</span>
      </div>
      <div className="legend"><span>{period(month)}</span>{prior && <span>{period(prior)} ({money(prior.expense)})</span>}</div>
    </>}
  </section>;
}

type Filters = { merchant: string; category: string };
const emptyFilters = { merchant: "", category: "" };
const normalize = (text: string) => text.trim().toLowerCase().normalize("NFD").replace(/\p{M}/gu, "");

function MovementSearch({ filters, categories, total, count, update }: {
  filters: Filters;
  categories: string[];
  total: number;
  count: number;
  update: (next: Filters) => void;
}) {
  const input = useRef<HTMLInputElement>(null);
  return <div className="movement-search">
    <input type="search" ref={input} aria-label="Buscar comercio" placeholder="Buscar comercio"
      value={filters.merchant} onChange={event => update({ ...filters, merchant: event.target.value })} />
    {categories.length > 1 && <select aria-label="Categoría" value={filters.category}
      onChange={event => update({ ...filters, category: event.target.value })}>
      <option value="">Todas las categorías</option>
      {categories.map(code => <option key={code} value={code}>{labels[code]}</option>)}
    </select>}
    <button className="link" disabled={!filters.merchant && !filters.category}
      onClick={() => { update(emptyFilters); input.current?.focus(); }}>
      <X />Limpiar filtros
    </button>
    <p role="status">{count} de {total} movimientos</p>
  </div>;
}

export default function MonthlyReview() {
  const [index, select] = useState(data.months.findIndex(m => m.month === data.selected));
  const [hidden, hide] = useState(false);
  const [collapsed, collapse] = useState(false);
  const [all, showRegister] = useState(false);
  const [drill, setDrill] = useState("");
  const [searches, setSearches] = useState<Record<string, Filters>>({});
  const scroll = useRef({ register: 0, summary: 0 });
  const page = all ? "register" : "summary";
  const navigate = (register: boolean) => {
    scroll.current[page] = document.scrollingElement?.scrollTop ?? 0;
    showRegister(register);
  };
  useEffect(() => {
    if (document.scrollingElement) document.scrollingElement.scrollTop = scroll.current[page];
  }, [page]);
  const filter = all ? "all" : drill;
  const filters = searches[filter] ?? emptyFilters;
  const month = data.months[index];
  const delta = month.delta;
  const featured = filter === "highlight";
  const category = month.categories.find(item => item.code === filter);
  const amount = (cents: number) => hidden ? "••••" : money(cents);
  const source = all ? month.rows : featured ? month.rows.filter(row => data.highlight.ids.includes(row.id))
    : category ? month.rows.filter(row => row.category === filter) : month.rows.slice(0, 5);
  const merchant = normalize(filters.merchant);
  const rows = source.filter(row => (!filters.category || row.category === filters.category)
    && (!merchant || normalize(row.merchant).includes(merchant)));
  const change = (by: number) => {
    select(index + by);
    setDrill("");
    setSearches({});
    scroll.current = { register: 0, summary: 0 };
  };
  const title = featured ? "Tres visitas adicionales" : labels[filter] || "Últimos movimientos";
  const showSourceAmount = (category || featured) && rows.length === source.length;
  const toggleList = () => {
    if (all || !drill) navigate(!all);
    else {
      setDrill("");
      setSearches({ ...searches, [drill]: emptyFilters });
    }
  };
  const maximum = Math.max(1, ...month.categories.map(item => Math.abs(item.delta ?? item.cents)));
  return <PreviewDisplay><div className={collapsed ? "shell folded" : "shell"}>
    <aside>
      <div className="brand">
        <svg viewBox="0 0 32 40" aria-hidden="true"><path fill="#90efd2" d="M1 13 25 0v12L8 22v13H1Z" />
          <path fill="#4dd3a9" d="M8 18 31 5v21L8 39Z" /><path fill="#1b806e" d="M8 18 25 8v4L8 22Z" /></svg>
        <span>Expense<br />Tracker</span>
      </div>
      <nav>{[["Resumen", ""], ["Movimientos", "all"]].map(([label, mode]) =>
        <button key={mode} aria-label={label} aria-current={all === !!mode ? "page" : undefined} onClick={() => navigate(!!mode)}>
          {mode ? <ArrowLeftRight /> : <Home />}<span>{label}</span>
        </button>)}</nav>
      <small>Demo<span> · Datos ficticios</span></small>
      <DisplayTrigger />
      <button className="collapse" aria-label={collapsed ? "Expandir menú" : "Contraer menú"} onClick={() => collapse(!collapsed)}>
        {collapsed ? <PanelLeftOpen /> : <PanelLeftClose />}<span>Contraer menú</span>
      </button>
    </aside>
    <main>
      <header className="line">
        <div><h1>{all ? "Movimientos" : "Resumen"}</h1>
          <p className={month.complete ? "" : "partial"}>{month.complete ? "Mes completo" : "Mes incompleto"} · Datos hasta el {day(month.through)}</p>
        </div>
        <div className="period">
          <button aria-label="Mes anterior" disabled={!index} onClick={() => change(-1)}><ChevronLeft /></button>
          <strong>{period(month)}</strong>
          <button aria-label="Mes siguiente" disabled={index === data.months.length - 1} onClick={() => change(1)}><ChevronRight /></button>
          <button aria-label={hidden ? "Mostrar importes" : "Ocultar importes"} onClick={() => hide(!hidden)}>
            {hidden ? <EyeOff /> : <Eye />}
          </button>
        </div>
      </header>
      {!all && <>
        <dl>{[
          [month.complete ? "Ahorro del mes" : "Ahorro hasta la fecha", amount(month.savings)],
          ["Ingresos", amount(month.income)], ["Gastos", amount(month.expense)],
          ["Tasa de ahorro", hidden ? "••••" : month.rateTenths == null ? "—" : (month.rateTenths / 10).toLocaleString("es") + " %"],
        ].map(([label, value]) => <div key={label}><dt>{label}</dt><dd>{value}</dd></div>)}</dl>
        {!hidden && <div className="analysis">
          <Spending month={month} prior={delta == null ? undefined : data.months[index - 1]} />
          <section className="drivers">
            <h2>{delta == null ? "Gastos por categoría" : `¿Por qué gastaste ${short(Math.abs(delta))} ${delta > 0 ? "más" : "menos"}?`}</h2>
            {month.categories.filter(item => item.delta !== 0).map(item => {
              const Icon = icons[item.code] ?? Tag;
              const n = item.delta ?? item.cents;
              return <button key={item.code} aria-pressed={filter === item.code} onClick={() => setDrill(item.code)}>
                <Icon />{labels[item.code]}<span className="bar">
                  <i style={{ width: Math.abs(n) / maximum * 100 + "%", background: item.delta != null && n > 0 ? "var(--coral)" : "var(--mint)" }} />
                </span><b>{item.delta != null && n > 0 ? "+" : ""}{short(n)}</b>
              </button>;
            })}
            {month.month === data.highlight.month && <button className="highlight" onClick={() => setDrill("highlight")}>
              Tres visitas adicionales suman {short(data.highlight.cents)}.
              <strong>Ver movimientos <ArrowRight /></strong>
            </button>}
          </section>
        </div>}
      </>}
      <section>
        <div className="line">
          {!all && <h2 aria-live="polite">{title}{showSourceAmount && " · " + amount(category?.cents ?? data.highlight.cents)}</h2>}
          <button className="link" onClick={toggleList}>
            {filter ? <>{all ? "Volver al resumen" : "Quitar filtro"} <X /></> : <>Ver todos <ArrowRight /></>}
          </button>
        </div>
        {filter && <MovementSearch filters={filters} categories={[...new Set(source.map(row => row.category))]}
          total={source.length} count={rows.length}
          update={next => setSearches({ ...searches, [filter]: next })} />}
        {!rows.length && <p className="no-matches">Sin resultados. Prueba otro comercio o limpia los filtros.</p>}
        <table aria-label="Movimientos">
          <thead><tr><th>Fecha</th><th>Comercio</th><th>Categoría</th><th>Importe</th></tr></thead>
          <tbody>{rows.map(row => {
            const Icon = icons[row.category] ?? Tag;
            return <tr key={row.id}><td>{day(row.date)}</td><td>{row.merchant}</td>
              <td><Icon />{labels[row.category]}</td><td>{amount(row.cents)}</td></tr>;
          })}</tbody>
        </table>
      </section>
    </main>
  </div></PreviewDisplay>;
}
