import { useEffect } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen } from "@tauri-apps/api/event";
import { Activity, BarChart3, History, Settings2, Stethoscope, Table2, X } from "lucide-react";
import { useAppState, type PageId } from "./hooks/useAppState";
import { api } from "./services/api";
import { StatusIndicator } from "./components/StatusIndicator";
import { Overview } from "./pages/Overview";
import { Usage } from "./pages/Usage";
import { Models } from "./pages/Models";
import { Sessions } from "./pages/Sessions";
import { Diagnostics } from "./pages/Diagnostics";
import { Settings } from "./pages/Settings";
import { normalizeLang, t } from "./i18n";

const NAV: Array<{ id: PageId; key: string; icon: typeof Activity }> = [
  { id: "overview", key: "nav.overview", icon: Activity },
  { id: "usage", key: "nav.usage", icon: BarChart3 },
  { id: "models", key: "nav.models", icon: Table2 },
  { id: "sessions", key: "nav.sessions", icon: History },
  { id: "diagnostics", key: "nav.diagnostics", icon: Stethoscope },
  { id: "settings", key: "nav.settings", icon: Settings2 },
];

export default function App() {
  const app = useAppState();
  const lang = normalizeLang(app.settings.language);

  // Show the window only after the React first screen has rendered (kills the
  // white startup flash — the window was created hidden).
  useEffect(() => {
    void getCurrentWindow().show();
  }, []);

  // Apply theme
  useEffect(() => {
    const mq = window.matchMedia("(prefers-color-scheme: light)");
    const apply = () => {
      const theme =
        app.settings.theme === "system"
          ? mq.matches
            ? "light"
            : "dark"
          : app.settings.theme;
      document.documentElement.dataset.theme = theme;
    };
    apply();
    mq.addEventListener("change", apply);
    return () => mq.removeEventListener("change", apply);
  }, [app.settings.theme]);

  // Apply user theme overrides (custom_theme_json) on top of the selected theme.
  useEffect(() => {
    const root = document.documentElement;
    const map: Record<string, string> = {
      accent: "--accent",
      bg: "--bg",
      card: "--bg-card",
      text: "--text",
      text_dim: "--text-dim",
      border: "--border",
      ok: "--ok",
      warn: "--warn",
      err: "--err",
    };
    let overrides: Record<string, string> | null = null;
    try {
      overrides = app.settings.custom_theme_json
        ? (JSON.parse(app.settings.custom_theme_json) as Record<string, string>)
        : null;
    } catch {
      overrides = null;
    }
    for (const [key, cssVar] of Object.entries(map)) {
      if (overrides?.[key]) {
        root.style.setProperty(cssVar, overrides[key]);
      } else {
        root.style.removeProperty(cssVar);
      }
    }
  }, [app.settings.custom_theme_json]);

  // Window shape is locked to rounded (product decision): CSS radius always
  // follows, native corners are set by Rust to match.
  useEffect(() => {
    document.documentElement.dataset.shape = "rounded";
  }, []);

  // Glass (no custom background) vs solid (custom background) panel surface.
  useEffect(() => {
    document.documentElement.dataset.bg = app.settings.bg_image ? "image" : "none";
  }, [app.settings.bg_image]);

  // Expose the window size preset so CSS can apply compact/normal/expanded
  // density rules (buttons/layout must not overlap at narrow widths).
  useEffect(() => {
    document.documentElement.dataset.size = app.settings.window_size || "normal";
  }, [app.settings.window_size]);

  // Focus dimming is done on the WebView CONTENT (event from Rust) so the
  // native layered alpha never changes on focus/blur — that is what triggered
  // the title-bar ghost behind the panel.
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void listen<number>("focus-opacity", (e) => {
      document.documentElement.style.opacity = String(e.payload);
    }).then((u) => {
      unlisten = u;
    });
    return () => {
      unlisten?.();
    };
  }, []);

  // At 100% opacity the panel must be fully opaque (no see-through): the
  // glass background is swapped for the solid one.
  useEffect(() => {
    document.documentElement.dataset.opaque = app.settings.opacity >= 0.999 ? "true" : "false";
  }, [app.settings.opacity]);

  const hideWindow = () => {
    void getCurrentWindow().hide();
  };

  const status = app.balance?.status ?? (app.hasKey ? "connecting" : "no-key");

  return (
    <div className="app-shell">
      {app.bgUrl && (
        <div
          className="bg-image"
          style={{
            backgroundImage: `url("${app.bgUrl}")`,
            backgroundSize: app.settings.bg_fit,
            opacity: app.settings.bg_opacity,
            filter: `brightness(${app.settings.bg_brightness}) blur(${app.settings.bg_blur}px)`,
          }}
        />
      )}
      <header className="titlebar" data-tauri-drag-region>
        <div className="titlebar-left" data-tauri-drag-region>
          <span className="app-title" data-tauri-drag-region>
            TokenPulse
          </span>
          <StatusIndicator status={status} />
        </div>
        <div className="titlebar-right">
          <button
            type="button"
            className="icon-btn"
            title={t(lang, "app.settings")}
            onClick={() => app.setPage("settings")}
          >
            <Settings2 size={14} />
          </button>
          <button type="button" className="icon-btn" title={t(lang, "app.minimizeTray")} onClick={hideWindow}>
            <X size={14} />
          </button>
        </div>
      </header>

      <main className="content">
        {!app.ready ? (
          <div className="loading">{t(lang, "common.loading")}</div>
        ) : (
          <>
            {app.page === "overview" && <Overview app={app} />}
            {app.page === "usage" && <Usage app={app} />}
            {app.page === "models" && <Models app={app} />}
            {app.page === "sessions" && <Sessions app={app} />}
            {app.page === "diagnostics" && <Diagnostics app={app} />}
            {app.page === "settings" && <Settings app={app} />}
          </>
        )}
      </main>

      <footer className="sponsor-footer">
        <button type="button" className="sponsor-link" onClick={() => void api.openExternalUrl("https://ifdian.net/a/Shirokka")} title="爱发电">
          爱发电
        </button>
        <span className="sponsor-sep">·</span>
        <button type="button" className="sponsor-link" onClick={() => void api.openExternalUrl("https://buymeacoffee.com/Shirokka")} title="Buy Me a Coffee">
          Buy Me a Coffee
        </button>
      </footer>

      <nav className="nav">
        {NAV.map(({ id, key, icon: Icon }) => (
          <button
            key={id}
            type="button"
            className={`nav-item ${app.page === id ? "active" : ""}`}
            onClick={() => app.setPage(id)}
          >
            <Icon size={15} />
            <span>{t(lang, key)}</span>
          </button>
        ))}
      </nav>

      <div className="toasts">
        {app.toasts.map((t, i) => (
          <div key={`${t.text}-${i}`} className={`toast toast-${t.kind}`} onClick={() => app.dismissToast(t)}>
            {t.text}
          </div>
        ))}
      </div>
    </div>
  );
}
