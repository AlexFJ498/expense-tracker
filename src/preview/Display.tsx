import * as Dialog from "@radix-ui/react-dialog";
import { Minus, Plus, Settings, X } from "lucide-react";
import { useEffect, useRef, useState, type ReactNode } from "react";

const storageKey = "expense-tracker:summary-demo:display:v1";
const themes = { dark: "Oscuro", light: "Claro", system: "Sistema" };
const densities = { compact: "Compacta", comfortable: "Cómoda" };
type Display = { theme: keyof typeof themes; density: keyof typeof densities; zoom: number };
const defaults: Display = { theme: "dark", density: "compact", zoom: 100 };

function readDisplay(): Display {
  try {
    const saved = JSON.parse(localStorage.getItem(storageKey) ?? "{}");
    const { theme, density, zoom } = saved;
    return {
      theme: theme === "light" || theme === "system" ? theme : defaults.theme,
      density: density === "comfortable" ? density : defaults.density,
      zoom: Number.isInteger(zoom) && zoom >= 50 && zoom <= 200 && zoom % 10 === 0 ? zoom : defaults.zoom,
    };
  } catch {
    return defaults;
  }
}

export function DisplayTrigger() {
  return <Dialog.Trigger className="settings" aria-label="Ajustes"><Settings /><span>Ajustes</span></Dialog.Trigger>;
}

export function PreviewDisplay({ children }: { children: ReactNode }) {
  const [display, setDisplay] = useState(readDisplay);
  const previous = useRef(display);
  useEffect(() => {
    if (previous.current === display) return;
    previous.current = display;
    try {
      localStorage.setItem(storageKey, JSON.stringify(display));
    } catch {
      // Private browsing may allow only in-memory changes.
    }
  }, [display]);

  function adjust(step: number) {
    setDisplay(current => {
      const zoom = step ? Math.min(200, Math.max(50, current.zoom + step)) : 100;
      return zoom === current.zoom ? current : { ...current, zoom };
    });
  }

  useEffect(() => {
    function onKey(event: KeyboardEvent) {
      if (!(event.ctrlKey || event.metaKey) || event.altKey || event.isComposing || event.defaultPrevented) return;
      if (event.target instanceof Element && event.target.closest("input, textarea, select, [contenteditable], [role=textbox]")) return;
      const step = event.key === "+" || event.key === "=" ? 10 : event.key === "-" ? -10 : event.key === "0" ? 0 : null;
      if (step === null) return;
      event.preventDefault();
      adjust(step);
    }
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, []);

  const { theme, density, zoom } = display;
  return <div className="preview-display" data-theme={theme} data-density={density} data-zoom={zoom}
    style={{ zoom: zoom / 100, "--screen": 10000 / zoom + "dvh" } as React.CSSProperties}>
    <Dialog.Root>
      <div className="viewport">{children}</div>
      <Dialog.Overlay className="shade">
        <Dialog.Content className="display-panel">
          <div className="line">
            <Dialog.Title>Visualización</Dialog.Title>
            <Dialog.Close aria-label="Cerrar ajustes"><X /></Dialog.Close>
          </div>
          <Dialog.Description>Solo para esta demo.</Dialog.Description>
          <fieldset><legend>Tema</legend>
            {(Object.keys(themes) as Display["theme"][]).map(value =>
              <button key={value} aria-pressed={theme === value} onClick={() => setDisplay({ ...display, theme: value })}>
                {themes[value]}
              </button>)}
          </fieldset>
          <fieldset><legend>Densidad</legend>
            {(Object.keys(densities) as Display["density"][]).map(value =>
              <button key={value} aria-pressed={density === value} onClick={() => setDisplay({ ...display, density: value })}>
                {densities[value]}
              </button>)}
          </fieldset>
          <fieldset><legend>Zoom</legend>
            <button aria-label="Reducir zoom" disabled={zoom === 50} onClick={() => adjust(-10)}><Minus /></button>
            <button aria-label="Restablecer zoom al 100 %" onClick={() => adjust(0)}><output>{zoom} %</output></button>
            <button aria-label="Aumentar zoom" disabled={zoom === 200} onClick={() => adjust(10)}><Plus /></button>
          </fieldset>
          <p>Ctrl o ⌘ con +, − o 0 para restablecer el zoom.</p>
        </Dialog.Content>
      </Dialog.Overlay>
    </Dialog.Root>
  </div>;
}
