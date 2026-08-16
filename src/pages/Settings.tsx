import { useEffect, useRef, useState } from "react";
import { Eye, EyeOff, KeyRound, Plus, Save, Trash2 } from "lucide-react";
import { ask, open, save } from "@tauri-apps/plugin-dialog";
import type { AppStateApi } from "../hooks/useAppState";
import { Button, Card, Row, Select, TextField, Toggle } from "../components/ui";
import { UsageTrackingCard } from "../components/UsageTrackingCard";
import type { AppSettings, PricingEntry } from "../types";
import type { DeviceInfo, SnapshotResult } from "../types";
import { api } from "../services/api";
import { parseOverviewModules } from "../services/storage";
import { LANGS, normalizeLang, t } from "../i18n";
import type { Lang } from "../i18n";
import type { UpdateCheckResult } from "../types";
import {
  CURRENCIES,
  formatAgo,
  formatMoney,
  formatTokens,
} from "../services/format";

const INTERVALS = [
  { value: "1", label: "1 minute" },
  { value: "5", label: "5 minutes" },
  { value: "10", label: "10 minutes" },
  { value: "30", label: "30 minutes" },
  { value: "0", label: "Manual" },
];

const AUTO_EXPORT_INTERVALS = [
  { value: "30", label: "set.interval30" },
  { value: "60", label: "set.interval1m" },
  { value: "300", label: "set.interval5m" },
  { value: "600", label: "set.interval10m" },
  { value: "1800", label: "set.interval30m" },
  { value: "3600", label: "set.interval60m" },
];

const THEMES = [
  { value: "dark", label: "Dark" },
  { value: "midnight", label: "Midnight" },
  { value: "graphite", label: "Graphite" },
  { value: "ocean", label: "Ocean" },
  { value: "forest", label: "Forest" },
  { value: "lavender", label: "Lavender" },
  { value: "rose", label: "Rose" },
  { value: "amber", label: "Amber" },
  { value: "obsidian", label: "Obsidian" },
  { value: "slate", label: "Slate" },
  { value: "arctic", label: "Arctic" },
  { value: "sage", label: "Sage" },
  { value: "monochrome", label: "Monochrome" },
  { value: "light", label: "Light" },
  { value: "system", label: "System" },
];

const CUSTOM_THEME_FIELDS: Array<{
  key: string;
  label: string;
  cssVar: string;
}> = [
  { key: "accent", label: "set.themeAccent", cssVar: "--accent" },
  { key: "bg", label: "set.themeBg", cssVar: "--bg" },
  { key: "card", label: "set.themeCard", cssVar: "--bg-card" },
  { key: "text", label: "set.themeText", cssVar: "--text" },
  { key: "text_dim", label: "set.themeTextDim", cssVar: "--text-dim" },
  { key: "border", label: "set.themeBorder", cssVar: "--border" },
  { key: "ok", label: "set.themeOk", cssVar: "--ok" },
  { key: "warn", label: "set.themeWarn", cssVar: "--warn" },
  { key: "err", label: "set.themeErr", cssVar: "--err" },
];

const OVERVIEW_MODULE_DEFS = [
  { key: "provider", label: "set.moduleProvider" },
  { key: "balance", label: "set.moduleBalance" },
  { key: "usage", label: "set.moduleUsage" },
  { key: "cost", label: "set.moduleCost" },
  { key: "top_recent", label: "set.moduleTopRecent" },
  { key: "budget", label: "set.moduleBudget" },
  { key: "chart", label: "set.moduleChart" },
] as const;

/** Parse custom_theme_json into a plain color map (defensive). */
function parseCustomTheme(json: string): Record<string, string> {
  if (!json) return {};
  try {
    const v = JSON.parse(json) as Record<string, unknown>;
    const out: Record<string, string> = {};
    for (const f of CUSTOM_THEME_FIELDS) {
      const val = v[f.key];
      if (typeof val === "string" && val) out[f.key] = val;
    }
    return out;
  } catch {
    return {};
  }
}

function CustomThemeEditor({
  json,
  onChange,
  lang,
}: {
  json: string;
  onChange: (nextJson: string) => void;
  lang: Lang;
}) {
  const L = normalizeLang(lang);
  const colors = parseCustomTheme(json);
  const set = (key: string, value: string) => {
    const next = { ...parseCustomTheme(json), [key]: value };
    onChange(JSON.stringify(next));
  };
  return (
    <div className="custom-theme-editor">
      {CUSTOM_THEME_FIELDS.map((f) => (
        <label key={f.key} className="color-field" title={f.cssVar}>
          <span>{t(L, f.label)}</span>
          <input
            type="color"
            value={toHexColor(colors[f.key])}
            onChange={(e) => set(f.key, e.target.value)}
          />
        </label>
      ))}
      <button
        type="button"
        className="icon-btn color-clear"
        title={t(L, "set.clearTheme")}
        onClick={() => onChange("")}
      >
        ✕
      </button>
    </div>
  );
}

function DashboardModulesSection({
  settings,
  apply,
  lang,
}: {
  settings: AppSettings;
  apply: (p: Partial<AppSettings>) => void;
  lang: Lang;
}) {
  const L = normalizeLang(lang);
  const modules = parseOverviewModules(settings.overview_modules);
  const enabled = new Set(modules);
  const setModules = (next: string[]) => apply({ overview_modules: JSON.stringify(next) });
  const toggle = (key: string, on: boolean) => {
    if (on) setModules([...modules, key]);
    else setModules(modules.filter((k) => k !== key));
  };
  const move = (key: string, dir: -1 | 1) => {
    const i = modules.indexOf(key);
    const j = i + dir;
    if (i < 0 || j < 0 || j >= modules.length) return;
    const next = [...modules];
    [next[i], next[j]] = [next[j], next[i]];
    setModules(next);
  };
  return (
    <div className="background-section">
      <div className="background-head">
        <span>{t(L, "set.dashboardModules")}</span>
      </div>
      <div className="module-editor">
        {OVERVIEW_MODULE_DEFS.map((m) => {
          const on = enabled.has(m.key);
          const idx = modules.indexOf(m.key);
          return (
            <div key={m.key} className={`module-row ${on ? "" : "module-off"}`}>
              <span className="module-label">{t(L, m.label)}</span>
              <span className="module-arrows">
                <button
                  type="button"
                  className="icon-btn"
                  disabled={!on || idx <= 0}
                  onClick={() => move(m.key, -1)}
                  title={t(L, "set.moveUp")}
                >
                  ↑
                </button>
                <button
                  type="button"
                  className="icon-btn"
                  disabled={!on || idx >= modules.length - 1}
                  onClick={() => move(m.key, 1)}
                  title={t(L, "set.moveDown")}
                >
                  ↓
                </button>
              </span>
              <Toggle checked={on} onChange={(v) => toggle(m.key, v)} label={t(L, "set.showModule").replace("{label}", t(L, m.label))} />
            </div>
          );
        })}
      </div>
    </div>
  );
}

function UpdateSection({
  settings,
  applyDebounced,
}: {
  settings: AppSettings;
  applyDebounced: (p: Partial<AppSettings>) => void;
}) {
  const lang = normalizeLang(settings.language);
  const [checking, setChecking] = useState(false);
  const [result, setResult] = useState<UpdateCheckResult | null>(null);
  const check = async () => {
    setChecking(true);
    try {
      setResult(await api.checkUpdate());
    } catch (e) {
      setResult({
        ok: false,
        message: t(lang, "set.checkFail").replace("{msg}", e instanceof Error ? e.message : String(e)),
        has_update: false,
        latest_version: null,
        download_url: null,
        current_version: "",
      });
    } finally {
      setChecking(false);
    }
  };
  return (
    <Card title={t(lang, "set.update")}>
      <Row label={t(lang, "set.githubRepo")} hint={t(lang, "set.hintRepo")}>
        <TextField
          value={settings.update_repo}
          onChange={(v) => applyDebounced({ update_repo: v })}
          placeholder="owner/name"
        />
      </Row>
      <Row label={t(lang, "set.currentVersion")}>
        <span className="capture-tool-status">{result?.current_version || "—"}</span>
      </Row>
      <div className="btn-row">
        <Button variant="secondary" disabled={checking} onClick={() => void check()}>
          {checking ? t(lang, "set.checking") : t(lang, "set.checkUpdate")}
        </Button>
      </div>
      {result && (
        <p className={`test-result ${result.has_update ? "err" : "ok"}`}>
          {result.message}
          {result.has_update && result.download_url && (
            <a
              href={result.download_url}
              target="_blank"
              rel="noreferrer"
              style={{ color: "var(--accent)", marginLeft: 6 }}
            >
            {t(lang, "set.goDownload")}
            </a>
          )}
        </p>
      )}
    </Card>
  );
}

/** Convert any color string to #rrggbb for <input type=color>; fallback #888888. */
function toHexColor(value: string | undefined): string {
  if (!value) return "#888888";
  const m = value.match(/^#([0-9a-f]{6})$/i);
  if (m) return value;
  const rgb = value.match(/rgba?\(\s*(\d+)[,\s]+(\d+)[,\s]+(\d+)/);
  if (rgb) {
    const to = (n: string) =>
      Math.max(0, Math.min(255, Number(n))).toString(16).padStart(2, "0");
    return `#${to(rgb[1])}${to(rgb[2])}${to(rgb[3])}`;
  }
  return "#888888";
}

/** Apply the theme immediately (not waiting for Save Settings). */
function applyThemeNow(theme: AppSettings["theme"]) {
  const mq = window.matchMedia("(prefers-color-scheme: light)");
  const resolved = theme === "system" ? (mq.matches ? "light" : "dark") : theme;
  document.documentElement.dataset.theme = resolved;
}

function ApiSection({ app, hasKey, lang }: { app: AppStateApi; hasKey: boolean; lang: Lang }) {
  const [key, setKey] = useState("");
  const [show, setShow] = useState(false);
  const [testing, setTesting] = useState(false);
  const [result, setResult] = useState<{ ok: boolean; message: string } | null>(null);

  const runTest = async () => {
    setTesting(true);
    setResult(null);
    const r = await app.testConnection(key.trim() || undefined);
    setResult(r);
    setTesting(false);
  };

  return (
    <Card title="API">
      <div className="field">
        <label>DeepSeek API Key</label>
        <div className="key-input">
          <KeyRound size={14} className="key-icon" />
          <TextField
            value={key}
            onChange={setKey}
            type={show ? "text" : "password"}
            placeholder={hasKey ? t(lang, "set.keySavedPlaceholder") : "sk-xxxxxxxxxxxxxxxx"}
          />
          <button
            type="button"
            className="icon-btn"
            onClick={() => setShow((v) => !v)}
            title={show ? t(lang, "set.hide") : t(lang, "set.show")}
          >
            {show ? <EyeOff size={14} /> : <Eye size={14} />}
          </button>
        </div>
      </div>

      <div className="btn-row">
        <Button variant="secondary" disabled={testing} onClick={() => void runTest()} title={t(lang, "set.testKey")}>
          {testing ? "Testing…" : "Test Connection"}
        </Button>
<Button
  variant="primary"
  disabled={!key.trim()}
  onClick={() => {
    void app.saveApiKey(key.trim()).then((ok) => {
      if (ok) setKey("");
    });
  }}
>
          Save
        </Button>
        <Button variant="danger" disabled={!hasKey} onClick={() => void app.clearApiKey()}>
          Clear
        </Button>
      </div>

      {result && (
        <p className={`test-result ${result.ok ? "ok" : "err"}`}>
          {result.ok ? "✓ " : "✕ "}
          {result.message}
        </p>
      )}
    </Card>
  );
}

function PricingSection({ app }: { app: AppStateApi }) {
  const lang = normalizeLang(app.settings.language);

  const [rows, setRows] = useState<PricingEntry[]>(app.pricing);
  const [saving, setSaving] = useState(false);
  const [backfilling, setBackfilling] = useState(false);

  useEffect(() => setRows(app.pricing), [app.pricing]);

  const update = (i: number, patch: Partial<PricingEntry>) => {
    setRows((rs) => rs.map((r, idx) => (idx === i ? { ...r, ...patch } : r)));
  };

  const saveRows = async () => {
    setSaving(true);
    const cleaned = rows
      .map((r) => ({
        ...r,
        provider_id: r.provider_id || "deepseek",
        model: r.model.trim(),
        input_cache_hit: Number(r.input_cache_hit) || 0,
        input_cache_miss: Number(r.input_cache_miss) || 0,
        output: Number(r.output) || 0,
        currency: r.currency || "CNY",
        basis: r.basis || "custom",
        effective_from: r.effective_from ?? null,
        enabled: r.enabled !== false,
      }))
      .filter((r) => r.model.length > 0);
    await app.savePricing(cleaned);
    setSaving(false);
    app.pushToast({ kind: "success", text: t(lang, "set.pricingSaved") });
  };

  return (
    <Card
      title="Pricing"
      right={
        <button
          type="button"
          className="icon-btn"
          title={t(lang, "set.addPrice")}
          onClick={() =>
            setRows((rs) => [
              ...rs,
              {
                provider_id: "deepseek",
                model: "",
                input_cache_hit: 0,
                input_cache_miss: 0,
                output: 0,
                currency: app.settings.currency || "CNY",
                basis: "custom",
                effective_from: null,
                enabled: true,
              },
            ])
          }
        >
          <Plus size={14} />
        </button>
      }
    >
      <p className="field-note">{t(lang, "set.pricingNote")}</p>
      <div className="pricing-list">
        {rows.map((r, i) => (
          <div key={i} className="pricing-row">
            <TextField value={r.model} onChange={(v) => update(i, { model: v })} placeholder={t(lang, "set.modelPlaceholder")} />
            <TextField value={String(r.input_cache_hit)} onChange={(v) => update(i, { input_cache_hit: Number(v) || 0 })} placeholder="Hit" title="Input Cache Hit" />
            <TextField value={String(r.input_cache_miss)} onChange={(v) => update(i, { input_cache_miss: Number(v) || 0 })} placeholder="Miss" title="Input Cache Miss" />
            <TextField value={String(r.output)} onChange={(v) => update(i, { output: Number(v) || 0 })} placeholder="Out" title="Output" />
            <Select
              value={r.currency || "CNY"}
              onChange={(v) => update(i, { currency: v })}
              options={CURRENCIES.map((c) => ({ value: c, label: c }))}
              title={t(lang, "set.pricingCurrency")}
            />
            <select
              className="select basis-select"
              title={t(lang, "set.pricingBasisTitle")}
              value={r.basis === "official" ? "official" : r.basis === "example" ? "example" : "custom"}
              onChange={(v) => update(i, { basis: v.target.value })}
            >
              <option value="official">Official</option>
              <option value="custom">Custom</option>
              <option value="example">Example</option>
            </select>
            <Toggle
              checked={r.enabled !== false}
              onChange={(v) => update(i, { enabled: v })}
              label={t(lang, "set.enablePrice")}
            />
            <button type="button" className="icon-btn danger" title={t(lang, "common.delete")} onClick={() => setRows((rs) => rs.filter((_, idx) => idx !== i))}>
              <Trash2 size={14} />
            </button>
          </div>
        ))}
      </div>
      <details className="capture-tool-advanced">
        <summary>Advanced / Details</summary>
        <ul>
          <li>{t(lang, "set.pricingDetails1")}</li>
          <li>{t(lang, "set.pricingDetails2")}</li>
        </ul>
      </details>
      <div className="btn-row">
        <Button
          variant="secondary"
          disabled={backfilling}
          onClick={() => {
            setBackfilling(true);
            void app.backfillResolve().finally(() => setBackfilling(false));
          }}
          title={t(lang, "set.backfillTitle")}
        >
          {backfilling ? t(lang, "set.backfilling") : t(lang, "set.backfill")}
        </Button>
        <Button variant="primary" disabled={saving} onClick={() => void saveRows()}>
          <Save size={13} /> Save Pricing
        </Button>
      </div>
    </Card>
  );
}

function ModelCorrectionSection({ app }: { app: AppStateApi }) {
  const lang = normalizeLang(app.settings.language);

  const [recorded, setRecorded] = useState<string[]>([]);
  const [aliases, setAliases] = useState<Record<string, string>>({});
  const [loaded, setLoaded] = useState(false);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    let alive = true;
    void Promise.all([api.getRecordedModels(), api.getModelAliases()])
      .then(([models, al]) => {
        if (!alive) return;
        setRecorded(models);
        setAliases(al);
        setLoaded(true);
      })
      .catch((e) => {
        if (!alive) return;
        app.pushToast({
          kind: "error",
          text: `${t(lang, "set.modelCorrectionLoadFail")}：${e instanceof Error ? e.message : String(e)}`,
        });
      });
    return () => {
      alive = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [app]);

  const setAlias = (raw: string, canonical: string) => {
    setAliases((prev) => {
      const next = { ...prev };
      const key = raw.trim().toLowerCase();
      if (canonical.trim()) next[key] = canonical.trim();
      else delete next[key];
      return next;
    });
  };

  const save = async () => {
    setSaving(true);
    try {
      const res = await api.saveModelAliases(aliases);
      app.pushToast({
        kind: "success",
        text: t(lang, "set.modelAliasSaved").replace("{n}", String(res.updated_records)),
      });
      const al = await api.getModelAliases();
      setAliases(al);
      void app.refreshAll();
    } catch (e) {
      app.pushToast({
        kind: "error",
        text: `${t(lang, "set.modelAliasSaveFail")}：${e instanceof Error ? e.message : String(e)}`,
      });
    } finally {
      setSaving(false);
    }
  };

  return (
    <Card title={t(lang, "set.modelCorrection")}>
      {!loaded ? (
        <div className="empty">{t(lang, "common.loading")}</div>
      ) : recorded.length === 0 ? (
        <div className="empty">{t(lang, "set.modelCorrectionEmpty")}</div>
      ) : (
        <div className="pricing-list">
          {recorded.map((m) => (
            <div key={m} className="model-correction-row">
              <span className="model-correction-name" title={m}>
                {m}
              </span>
              <TextField
                value={aliases[m.trim().toLowerCase()] ?? ""}
                onChange={(v) => setAlias(m, v)}
                placeholder={t(lang, "set.modelCorrectionPlaceholder")}
                title={t(lang, "set.modelCorrectionPlaceholder")}
              />
            </div>
          ))}
        </div>
      )}
      <div className="btn-row">
        <Button variant="primary" disabled={saving || !loaded} onClick={() => void save()}>
          <Save size={13} /> {t(lang, "common.save")}
        </Button>
      </div>
    </Card>
  );
}

function AccountsSection({ app }: { app: AppStateApi }) {

  const lang = normalizeLang(app.settings.language);

  const [name, setName] = useState("");
  const [key, setKey] = useState("");
  const [busy, setBusy] = useState(false);

  const add = async () => {
    if (!key.trim()) {
    app.pushToast({ kind: "warning", text: t(lang, "set.enterApiKey") });
      return;
    }
    setBusy(true);
    const ok = await app.addAccount(name, key.trim());
    setBusy(false);
    if (ok) {
      setName("");
      setKey("");
    }
  };

  return (
    <Card title={t(lang, "set.accounts")}>
      <p className="field-note">{t(lang, "set.accountHint")}</p>
      <p className="account-tag">
        {t(lang, "set.activeAccount")}
        {app.accounts.find((a) => a.is_active)?.name ??
          app.accounts.find((a) => a.is_active)?.id ??
          "default"}
      </p>
      <div className="capture-tools">
        {app.accounts.map((a) => (
          <div key={a.id} className="capture-tool">
            <div className="capture-tool-main">
              <span className="capture-tool-name">{a.name}</span>
              <span className={`dot ${a.has_key ? "st-ok" : "st-warn"}`} />
          <span className="capture-tool-status">{a.has_key ? t(lang, "set.hasKey") : t(lang, "set.noKey")}</span>
          {a.is_active && <span className="capture-tool-method">{t(lang, "set.active")}</span>}
            </div>
            <div className="capture-tool-actions">
              {!a.is_active && (
                <Button variant="secondary" className="capture-btn" onClick={() => void app.setActiveAccount(a.id)}>
                  {t(lang, "set.setActive")}
                </Button>
              )}
              {a.id !== "default" && (
                <Button variant="danger" className="capture-btn" onClick={() => void app.removeAccount(a.id)}>
                  {t(lang, "common.delete")}
                </Button>
              )}
            </div>
          </div>
        ))}
      </div>
      <div className="btn-row">
        <TextField value={name} onChange={setName} placeholder={t(lang, "set.accountPlaceholder")} />
        <TextField value={key} onChange={setKey} type="password" placeholder="DeepSeek API Key" />
        <Button variant="primary" disabled={busy} onClick={() => void add()}>
          {t(lang, "set.addAccount")}
        </Button>
      </div>
    </Card>
  );
}

function ProvidersSection({ app }: { app: AppStateApi }) {
  const lang = normalizeLang(app.settings.language);

  const [name, setName] = useState("");
  const [baseUrl, setBaseUrl] = useState("");
  const [defaultModel, setDefaultModel] = useState("");
  const [busy, setBusy] = useState(false);
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editName, setEditName] = useState("");
  const [editBaseUrl, setEditBaseUrl] = useState("");
  const [editModel, setEditModel] = useState("");
  // Per-provider key / connection-test UI state.
  const [keyOpen, setKeyOpen] = useState<Record<string, boolean>>({});
  const [keyInput, setKeyInput] = useState<Record<string, string>>({});
  const [busyKey, setBusyKey] = useState<Record<string, boolean>>({});
  const [busyTest, setBusyTest] = useState<Record<string, boolean>>({});
  const [testResult, setTestResult] = useState<
    Record<string, { ok: boolean; message: string }>
  >({});
  const [busyModels, setBusyModels] = useState<Record<string, boolean>>({});
  const [modelCount, setModelCount] = useState<Record<string, number>>({});

  const statsByProvider = new Map(
    app.providerStats.map((s) => [s.provider.toLowerCase(), s]),
  );
  const keyStatus = new Map(
    app.providerKeyStatuses.map((k) => [k.provider_id, k.has_key]),
  );

  const add = async () => {
    setBusy(true);
    const ok = await app.addProvider(name, "openai_compatible", baseUrl, defaultModel);
    setBusy(false);
    if (ok) {
      setName("");
      setBaseUrl("");
      setDefaultModel("");
    }
  };

  return (
    <Card title="Providers">
      <p className="field-note">
        {t(lang, "set.providerIntro")}
      </p>
      <div className="capture-tools">
        {app.providers.map((p) => {
          const stat =
            statsByProvider.get(p.name.toLowerCase()) ??
            statsByProvider.get(p.id.toLowerCase());
          const editing = editingId === p.id;
          const hasKey = keyStatus.get(p.id) ?? false;
          const isCustom = !p.builtin;
          return (
            <div key={p.id} className="capture-tool">
              <div className="capture-tool-main">
                <span className="capture-tool-name">{p.name}</span>
                <span className={`dot ${p.enabled ? "st-ok" : "st-muted"}`} />
                <span className="capture-tool-status">
                  {p.enabled ? t(lang, "set.enabled") : t(lang, "set.disabled")}
                </span>
                <span className="capture-tool-method">
                  {p.api_type === "deepseek" ? "DeepSeek" : "OpenAI-Compatible"}
                </span>
                {isCustom && (
                  <span className={`dot ${hasKey ? "st-ok" : "st-muted"}`} />
                )}
                {isCustom && (
                  <span className="capture-tool-status">
                    {hasKey ? t(lang, "set.keyConfigured") : t(lang, "set.keyNotConfigured")}
                  </span>
                )}
              </div>
              {editing ? (
                <div className="btn-row">
                  <TextField value={editName} onChange={setEditName} placeholder={t(lang, "set.namePlaceholder")} />
                  <TextField value={editBaseUrl} onChange={setEditBaseUrl} placeholder="Base URL" />
                  <TextField value={editModel} onChange={setEditModel} placeholder={t(lang, "set.defaultModelPlaceholder")} />
                  <Button
                    variant="primary"
                    className="capture-btn"
                    onClick={() => {
                      void app
                        .updateProvider(p.id, {
                          name: editName,
                          baseUrl: editBaseUrl,
                          defaultModel: editModel,
                        })
                        .then(() => setEditingId(null));
                    }}
                  >
                    {t(lang, "common.save")}
                  </Button>
                  <Button variant="ghost" className="capture-btn" onClick={() => setEditingId(null)}>
                    {t(lang, "common.cancel")}
                  </Button>
                </div>
              ) : (
                <div className="capture-tool-detail">
                  <div>
                    {p.base_url}
                    {p.default_model ? t(lang, "set.defaultModelSuffix").replace("{model}", p.default_model) : ""}
                  </div>
                  {stat && (
                    <div>
                      {formatTokens(stat.total_tokens)} tokens ·{" "}
                      {t(lang, "set.requestsSuffix").replace("{n}", stat.requests.toLocaleString())}
                      {stat.last_used_at ? t(lang, "set.lastUsedSuffix").replace("{ago}", formatAgo(stat.last_used_at, lang)) : ""}
                    </div>
                  )}
                  <div>
                    {t(lang, "set.capability")}{" "}{p.api_type === "deepseek" ? t(lang, "set.supported") : t(lang, "set.notIntegrated")} · {t(lang, "set.localCapture")} · {t(lang, "set.priceConfig")}
                  </div>
                  {isCustom && testResult[p.id] && (
                    <div className={testResult[p.id].ok ? "cap-note-ok" : "cap-note-err"}>
                      {testResult[p.id].message}
                    </div>
                  )}
                  {isCustom && modelCount[p.id] !== undefined && (
                    <div className="cap-note-ok">
                      {t(lang, "set.pulledModels").replace("{n}", String(modelCount[p.id]))}
                    </div>
                  )}
                  {isCustom && keyOpen[p.id] && (
                    <div className="btn-row">
                      <TextField
                        type="password"
                        value={keyInput[p.id] ?? ""}
                        onChange={(v) => setKeyInput((s) => ({ ...s, [p.id]: v }))}
          placeholder={t(lang, "set.pasteKeyPlaceholder")}
                      />
                      <Button
                        variant="primary"
                        className="capture-btn"
                        disabled={busyKey[p.id]}
                        onClick={async () => {
                          setBusyKey((s) => ({ ...s, [p.id]: true }));
                          const ok = await app.saveProviderApiKey(
                            p.id,
                            keyInput[p.id] ?? "",
                          );
                          setBusyKey((s) => ({ ...s, [p.id]: false }));
                          if (ok) {
                            setKeyInput((s) => ({ ...s, [p.id]: "" }));
                            setKeyOpen((s) => ({ ...s, [p.id]: false }));
                          }
                        }}
                      >
                    {t(lang, "common.save")}
                      </Button>
                      <Button
                        variant="ghost"
                        className="capture-btn"
                        disabled={busyKey[p.id]}
                        onClick={() => setKeyOpen((s) => ({ ...s, [p.id]: false }))}
                      >
                    {t(lang, "common.cancel")}
                      </Button>
                      {hasKey && (
                        <Button
                          variant="danger"
                          className="capture-btn"
                          disabled={busyKey[p.id]}
                          onClick={async () => {
                            setBusyKey((s) => ({ ...s, [p.id]: true }));
                            await app.clearProviderApiKey(p.id);
                            setBusyKey((s) => ({ ...s, [p.id]: false }));
                            setKeyOpen((s) => ({ ...s, [p.id]: false }));
                          }}
                        >
                        {t(lang, "set.clearKey")}
                        </Button>
                      )}
                    </div>
                  )}
                </div>
              )}
              <div className="capture-tool-actions">
                <Toggle
                  checked={p.enabled}
                  onChange={(v) => void app.updateProvider(p.id, { enabled: v })}
                label={t(lang, "set.enableDisable")}
                />
                {!p.builtin && (
                  <>
                    <Button
                      variant="secondary"
                      className="capture-btn"
                      onClick={() =>
                        setKeyOpen((s) => ({ ...s, [p.id]: !s[p.id] }))
                      }
                    >
                      {t(lang, "set.configureKey")}
                    </Button>
                    <Button
                      variant="secondary"
                      className="capture-btn"
                      disabled={busyTest[p.id]}
                      onClick={async () => {
                        setBusyTest((s) => ({ ...s, [p.id]: true }));
                        const r = await app.testCustomProvider(p.id);
                        setBusyTest((s) => ({ ...s, [p.id]: false }));
                        if (r) {
                          setTestResult((s) => ({
                            ...s,
                            [p.id]: { ok: r.ok, message: r.message },
                          }));
                        }
                      }}
                    >
                      {busyTest[p.id] ? t(lang, "set.testing") : t(lang, "set.testConnection")}
                    </Button>
                    <Button
                      variant="secondary"
                      className="capture-btn"
                      disabled={busyModels[p.id] || !hasKey}
                      title={hasKey ? t(lang, "set.pullModelsTitle") : t(lang, "set.configureKeyFirst")}
                      onClick={async () => {
                        setBusyModels((s) => ({ ...s, [p.id]: true }));
                        const models = await app.refreshCustomProviderModels(p.id);
                        setBusyModels((s) => ({ ...s, [p.id]: false }));
                        if (models) {
                          setModelCount((s) => ({ ...s, [p.id]: models.length }));
                        }
                      }}
                    >
                      {busyModels[p.id] ? t(lang, "set.pulling") : t(lang, "set.pullModels")}
                    </Button>
                    <Button
                      variant="secondary"
                      className="capture-btn"
                      onClick={() => {
                        setEditingId(p.id);
                        setEditName(p.name);
                        setEditBaseUrl(p.base_url);
                        setEditModel(p.default_model);
                      }}
                    >
                      {t(lang, "set.edit")}
                    </Button>
                    <Button
                      variant="danger"
                      className="capture-btn"
                      onClick={() => void app.removeProvider(p.id)}
                    >
                  {t(lang, "common.delete")}
                    </Button>
                  </>
                )}
              </div>
            </div>
          );
        })}
      </div>
      <div className="btn-row">
        <TextField value={name} onChange={setName} placeholder={t(lang, "set.providerNamePlaceholder")} />
        <TextField
          value={baseUrl}
          onChange={setBaseUrl}
          placeholder={t(lang, "set.providerBaseUrlPlaceholder")}
        />
        <TextField value={defaultModel} onChange={setDefaultModel} placeholder={t(lang, "set.defaultModelOptionalPlaceholder")} />
        <Button
          variant="primary"
          disabled={busy || !name.trim() || !baseUrl.trim()}
          onClick={() => void add()}
        >
          {t(lang, "set.addProvider")}
        </Button>
      </div>
      <details className="capture-tool-advanced">
        <summary>Advanced / Details</summary>
        <ul>
          <li>{t(lang, "set.provDetails1")}</li>
          <li>{t(lang, "set.provDetails2")}</li>
          <li>{t(lang, "set.provDetails3")}</li>
          <li>{t(lang, "set.provDetails4")}</li>
          <li>{t(lang, "set.provDetails5")}</li>
          <li>{t(lang, "set.provDetails6")}</li>
        </ul>
      </details>
    </Card>
  );
}

function SubscriptionsSection({ app }: { app: AppStateApi }) {
  const lang = normalizeLang(app.settings.language);

  const [providerId, setProviderId] = useState("deepseek");
  const [accountId, setAccountId] = useState("default");
  const [plan, setPlan] = useState("");
  const [price, setPrice] = useState("");
  const [currency, setCurrency] = useState("CNY");
  const [renewal, setRenewal] = useState("");
  const [duration, setDuration] = useState("");
  const [editingId, setEditingId] = useState<string | null>(null);
  const [ePlan, setEPlan] = useState("");
  const [ePrice, setEPrice] = useState("");
  const [eCurrency, setECurrency] = useState("CNY");
  const [eRenewal, setERenewal] = useState("");

  const add = async () => {
    const ok = await app.addSubscription({
      providerId,
      accountId,
      plan,
      price: Number(price) || 0,
      currency,
      renewalDate: renewal || undefined,
      durationDays: Number(duration) > 0 ? Number(duration) : undefined,
    });
    if (ok) {
      setPlan("");
      setPrice("");
      setRenewal("");
      setDuration("");
    }
  };

  const remainingDays = (date: string | null): number | null => {
    if (!date) return null;
    const d = new Date(`${date}T00:00:00`).getTime();
    if (Number.isNaN(d)) return null;
    return Math.ceil((d - Date.now()) / 86_400_000);
  };

  return (
    <Card title={t(lang, "set.subscriptions")}>
      <p className="field-note">
        {t(lang, "sub.intro")}
      </p>
      <div className="capture-tools">
        {app.subscriptions.length === 0 && (
          <p className="empty-note">{t(lang, "sub.empty")}</p>
        )}
        {app.subscriptions.map((s) => {
          const editing = editingId === s.id;
          const remain = remainingDays(s.renewal_date);
          return (
            <div key={s.id} className="capture-tool">
              <div className="capture-tool-main">
                <span className="capture-tool-name">{s.plan}</span>
                <span className="capture-tool-status">
                  {s.provider_id} · {s.account_id}
                </span>
                <span className="capture-tool-method">{formatMoney(s.price, s.currency)}</span>
              </div>
              {editing ? (
                <div className="btn-row">
          <TextField value={ePlan} onChange={setEPlan} placeholder={t(lang, "sub.planPlaceholder")} />
          <TextField value={ePrice} onChange={setEPrice} placeholder={t(lang, "sub.pricePlaceholder")} />
                  <Select
                    value={eCurrency}
                    onChange={setECurrency}
                    options={CURRENCIES.map((c) => ({ value: c, label: c }))}
                  />
          <TextField value={eRenewal} onChange={setERenewal} placeholder={t(lang, "sub.renewalPlaceholder")} />
                  <Button
                    variant="primary"
                    className="capture-btn"
                    onClick={() => {
                      void app
                        .updateSubscription(s.id, {
                          plan: ePlan,
                          price: Number(ePrice) || 0,
                          currency: eCurrency,
                          renewalDate: eRenewal || null,
                        })
                        .then(() => setEditingId(null));
                    }}
                  >
                    {t(lang, "common.save")}
                  </Button>
                  <Button variant="ghost" className="capture-btn" onClick={() => setEditingId(null)}>
                    {t(lang, "common.cancel")}
                  </Button>
                </div>
              ) : (
                <div className="capture-tool-detail">
                  <div>
              {s.renewal_date ? t(lang, "sub.renewal").replace("{date}", s.renewal_date) : t(lang, "sub.noRenewal")}
                    {remain != null && (
                      <span>
              ({remain > 0 ? t(lang, "sub.daysLeft").replace("{n}", String(remain)) : remain === 0 ? t(lang, "sub.today") : t(lang, "sub.daysOverdue").replace("{n}", String(-remain))})
                      </span>
                    )}
              {s.duration_days ? t(lang, "sub.daysSuffix").replace("{n}", String(s.duration_days)) : ""}
                  </div>
                  <div>
              {t(lang, "sub.monthCost").replace("{amount}", formatMoney(s.month_usage_cost, s.month_usage_currency))}
                    {s.break_even_multiple != null && (
                      <>
              {t(lang, "sub.breakEven").replace("{n}", s.break_even_multiple.toFixed(2))}
                      </>
                    )}
                  </div>
                </div>
              )}
              <div className="capture-tool-actions">
                <Button
                  variant="secondary"
                  className="capture-btn"
                  onClick={() => {
                    setEditingId(s.id);
                    setEPlan(s.plan);
                    setEPrice(String(s.price));
                    setECurrency(s.currency);
                    setERenewal(s.renewal_date ?? "");
                  }}
                >
                      {t(lang, "set.edit")}
                </Button>
                <Button
                  variant="danger"
                  className="capture-btn"
                  onClick={() => void app.removeSubscription(s.id)}
                >
                  {t(lang, "common.delete")}
                </Button>
              </div>
            </div>
          );
        })}
      </div>
      <div className="btn-row">
        <Select
          value={providerId}
          onChange={setProviderId}
          options={app.providers.map((p) => ({ value: p.id, label: p.name }))}
        />
        <Select
          value={accountId}
          onChange={setAccountId}
          options={app.accounts.map((a) => ({ value: a.id, label: a.name }))}
        />
        <TextField value={plan} onChange={setPlan} placeholder={t(lang, "sub.planPlaceholder2")} />
        <TextField value={price} onChange={setPrice} placeholder={t(lang, "sub.pricePlaceholder")} />
        <Select
          value={currency}
          onChange={setCurrency}
          options={CURRENCIES.map((c) => ({ value: c, label: c }))}
        />
        <TextField value={renewal} onChange={setRenewal} placeholder={t(lang, "sub.renewalPlaceholder")} />
        <TextField value={duration} onChange={setDuration} placeholder={t(lang, "sub.durationPlaceholder")} />
        <Button variant="primary" disabled={!plan.trim()} onClick={() => void add()}>
        {t(lang, "sub.add")}
        </Button>
      </div>
    </Card>
  );
}

function DataSection({
  app,
  settings,
  apply,
}: {
  app: AppStateApi;
  settings: AppSettings;
  apply: (p: Partial<AppSettings>) => void;
  lang: Lang;
}) {
  const lang = normalizeLang(settings.language);
  const [exporting, setExporting] = useState(false);
  const [snapshotting, setSnapshotting] = useState(false);
  const [backingUp, setBackingUp] = useState(false);

  const kindLabel = (k: string) => t(lang, `data.kind${k.charAt(0).toUpperCase()}${k.slice(1)}`);
  const exportAs = async (format: "csv" | "json") => {
    setExporting(true);
    try {
      const path = await save({
        title: t(lang, "data.exportUsageTitle").replace("{fmt}", format.toUpperCase()),
        defaultPath: `deepseek-usage.${format}`,
        filters: [{ name: format.toUpperCase(), extensions: [format] }],
      });
      if (path) {
        const res = await api.exportUsage(path, format);
        app.pushToast({ kind: "success", text: t(lang, "data.exportedCount").replace("{n}", String(res.records)) });
      }
    } catch (e) {
      app.pushToast({ kind: "error", text: t(lang, "data.exportFail").replace("{msg}", e instanceof Error ? e.message : String(e)) });
    } finally {
      setExporting(false);
    }
  };

  const exportIncremental = async (format: "csv" | "json") => {
    setExporting(true);
    try {
      const path = await save({
        title: t(lang, "data.exportIncrementalTitle").replace("{fmt}", format.toUpperCase()),
        defaultPath: `tokenpulse-usage-incremental.${format}`,
        filters: [{ name: format.toUpperCase(), extensions: [format] }],
      });
      if (path) {
        const res = await api.exportUsageIncremental(path, format);
        if (res.skipped) {
          app.pushToast({ kind: "info", text: t(lang, "data.noNewRecords") });
        } else {
          app.pushToast({ kind: "success", text: t(lang, "data.incrementalExported").replace("{n}", String(res.records)) });
        }
      }
    } catch (e) {
      app.pushToast({ kind: "error", text: t(lang, "data.incrementalFail").replace("{msg}", e instanceof Error ? e.message : String(e)) });
    } finally {
      setExporting(false);
    }
  };

  const exportEntity = async (
    kind: "sessions" | "models" | "costs" | "projects" | "subscriptions" | "providers" | "accounts",
    format: "csv" | "json",
  ) => {
    setExporting(true);
    try {
      const path = await save({
        title: t(lang, "data.exportEntityTitle").replace("{kind}", kindLabel(kind)).replace("{fmt}", format.toUpperCase()),
        defaultPath: `tokenpulse-${kind}.${format}`,
        filters: [{ name: format.toUpperCase(), extensions: [format] }],
      });
      if (path) {
        const res =
          kind === "sessions"
            ? await api.exportSessions(path, format)
            : kind === "models"
              ? await api.exportModels(path, format)
              : kind === "costs"
                ? await api.exportCosts(path, format)
                : kind === "projects"
                  ? await api.exportProjects(path, format)
                  : kind === "subscriptions"
                    ? await api.exportSubscriptions(path, format)
                    : kind === "providers"
                      ? await api.exportProviders(path, format)
                      : await api.exportAccounts(path, format);
        app.pushToast({
          kind: "success",
          text: t(lang, "data.exportedEntity").replace("{n}", String(res.records)).replace("{kind}", kindLabel(kind)),
        });
      }
    } catch (e) {
      app.pushToast({
        kind: "error",
        text: t(lang, "data.exportEntityFail").replace("{kind}", kindLabel(kind)).replace("{msg}", e instanceof Error ? e.message : String(e)),
      });
    } finally {
      setExporting(false);
    }
  };

  const clearHistory = async () => {
    const ok = await ask(t(lang, "data.clearConfirm"), {
      title: t(lang, "data.clearTitle"),
      kind: "warning",
      okLabel: t(lang, "common.delete"),
      cancelLabel: t(lang, "common.cancel"),
    });
    if (!ok) return;
    try {
      await api.clearUsageHistory();
      app.pushToast({ kind: "info", text: t(lang, "data.cleared") });
      void app.refreshAll();
    } catch (e) {
      app.pushToast({ kind: "error", text: t(lang, "data.deleteFail").replace("{msg}", e instanceof Error ? e.message : String(e)) });
    }
  };

  const exportSnapshot = async () => {
    setSnapshotting(true);
    try {
      const path = await save({
        title: t(lang, "data.snapshotExportTitle"),
        defaultPath: "tokenpulse-snapshot.json",
        filters: [{ name: "JSON", extensions: ["json"] }],
      });
      if (path) {
        const res = await api.exportSnapshot(path);
        app.pushToast({
          kind: "success",
          text: t(lang, "data.snapshotExported").replace("{n}", String(res.records)).replace("{m}", String(res.pricing)),
        });
      }
    } catch (e) {
      app.pushToast({ kind: "error", text: t(lang, "data.snapshotExportFail").replace("{msg}", e instanceof Error ? e.message : String(e)) });
    } finally {
      setSnapshotting(false);
    }
  };

  const importSnapshot = async () => {
    const ok = await ask(
      t(lang, "data.importConfirm"),
      { title: t(lang, "data.importTitle"), kind: "warning", okLabel: t(lang, "data.import"), cancelLabel: t(lang, "common.cancel") },
    );
    if (!ok) return;
    setSnapshotting(true);
    try {
      const path = await open({
        title: t(lang, "data.importPickerTitle"),
        multiple: false,
        directory: false,
        filters: [{ name: "JSON", extensions: ["json"] }],
      });
      if (typeof path === "string") {
        const res = await api.importSnapshot(path);
        app.pushToast({
          kind: res.records > 0 ? "success" : "info",
          text: t(lang, "data.importDone").replace("{n}", String(res.records)).replace("{m}", String(res.skipped_records)).replace("{p}", String(res.pricing)),
        });
        void app.refreshAll();
      }
    } catch (e) {
      app.pushToast({ kind: "error", text: t(lang, "data.importFail").replace("{msg}", e instanceof Error ? e.message : String(e)) });
    } finally {
      setSnapshotting(false);
    }
  };

  const backupDb = async () => {
    setBackingUp(true);
    try {
      const path = await save({
        title: t(lang, "data.backupTitle"),
        defaultPath: `tokenpulse-backup-${new Date().toISOString().slice(0, 10)}.db`,
        filters: [{ name: "SQLite", extensions: ["db"] }],
      });
      if (path) {
        await api.backupDatabase(path);
        app.pushToast({ kind: "success", text: t(lang, "data.backedUp") });
      }
    } catch (e) {
      app.pushToast({ kind: "error", text: t(lang, "data.backupFail").replace("{msg}", e instanceof Error ? e.message : String(e)) });
    } finally {
      setBackingUp(false);
    }
  };

  const restoreDb = async () => {
    const ok = await ask(
      t(lang, "data.restoreConfirm"),
      { title: t(lang, "data.restoreTitle"), kind: "warning", okLabel: t(lang, "data.continue"), cancelLabel: t(lang, "common.cancel") },
    );
    if (!ok) return;
    setBackingUp(true);
    try {
      const path = await open({
        title: t(lang, "data.restorePickerTitle"),
        multiple: false,
        directory: false,
        filters: [{ name: "SQLite", extensions: ["db"] }],
      });
      if (typeof path === "string") {
        const msg = await api.restoreDatabase(path);
        app.pushToast({ kind: "info", text: msg });
      }
    } catch (e) {
      app.pushToast({ kind: "error", text: t(lang, "data.restoreFail").replace("{msg}", e instanceof Error ? e.message : String(e)) });
    } finally {
      setBackingUp(false);
    }
  };

  const pickAutoExportPath = async () => {
    try {
      const path = await save({
        title: t(lang, "data.autoExportPickerTitle"),
        defaultPath: "tokenpulse-usage.csv",
        filters: [
          { name: settings.auto_export_format === "json" ? "JSON" : "CSV", extensions: [settings.auto_export_format] },
        ],
      });
      if (path) apply({ auto_export_path: path });
    } catch (e) {
      app.pushToast({ kind: "error", text: t(lang, "data.pickPathFail").replace("{msg}", e instanceof Error ? e.message : String(e)) });
    }
  };

  return (
    <Card title={t(lang, "set.data")}>
      <div className="btn-row">
        <Button variant="secondary" disabled={exporting} onClick={() => void exportAs("csv")}>
          {t(lang, "data.exportCsv")}
        </Button>
        <Button variant="secondary" disabled={exporting} onClick={() => void exportAs("json")}>
          {t(lang, "data.exportJson")}
        </Button>
        <Button variant="secondary" disabled={exporting} onClick={() => void exportIncremental("csv")}>
          {t(lang, "data.incrementalCsv")}
        </Button>
        <Button variant="secondary" disabled={exporting} onClick={() => void exportIncremental("json")}>
          {t(lang, "data.incrementalJson")}
        </Button>
        <Button variant="danger" onClick={() => void clearHistory()}>
          {t(lang, "data.clearHistory")}
        </Button>
      </div>
      <div className="btn-row">
        <Button variant="secondary" disabled={snapshotting} onClick={() => void exportSnapshot()}>
          {t(lang, "data.exportSnapshot")}
        </Button>
        <Button variant="secondary" disabled={snapshotting} onClick={() => void importSnapshot()}>
          {t(lang, "data.importSnapshot")}
        </Button>
      </div>
      <div className="btn-row">
        <Button variant="secondary" disabled={exporting} onClick={() => void exportEntity("sessions", "csv")}>
          {t(lang, "data.kindSessions")} CSV
        </Button>
        <Button variant="secondary" disabled={exporting} onClick={() => void exportEntity("sessions", "json")}>
          {t(lang, "data.kindSessions")} JSON
        </Button>
        <Button variant="secondary" disabled={exporting} onClick={() => void exportEntity("models", "csv")}>
          {t(lang, "data.kindModels")} CSV
        </Button>
        <Button variant="secondary" disabled={exporting} onClick={() => void exportEntity("models", "json")}>
          {t(lang, "data.kindModels")} JSON
        </Button>
      </div>
      <div className="btn-row">
        <Button variant="secondary" disabled={exporting} onClick={() => void exportEntity("costs", "csv")}>
          {t(lang, "data.kindCosts")} CSV
        </Button>
        <Button variant="secondary" disabled={exporting} onClick={() => void exportEntity("costs", "json")}>
          {t(lang, "data.kindCosts")} JSON
        </Button>
        <Button variant="secondary" disabled={exporting} onClick={() => void exportEntity("projects", "csv")}>
          {t(lang, "data.kindProjects")} CSV
        </Button>
        <Button variant="secondary" disabled={exporting} onClick={() => void exportEntity("projects", "json")}>
          {t(lang, "data.kindProjects")} JSON
        </Button>
      </div>
      <div className="btn-row">
        <Button variant="secondary" disabled={exporting} onClick={() => void exportEntity("subscriptions", "csv")}>
          {t(lang, "data.kindSubscriptions")} CSV
        </Button>
        <Button variant="secondary" disabled={exporting} onClick={() => void exportEntity("subscriptions", "json")}>
          {t(lang, "data.kindSubscriptions")} JSON
        </Button>
      </div>
      <div className="btn-row">
        <Button variant="secondary" disabled={exporting} onClick={() => void exportEntity("providers", "csv")}>
          Providers CSV
        </Button>
        <Button variant="secondary" disabled={exporting} onClick={() => void exportEntity("providers", "json")}>
          Providers JSON
        </Button>
        <Button variant="secondary" disabled={exporting} onClick={() => void exportEntity("accounts", "csv")}>
          {t(lang, "data.kindAccounts")} CSV
        </Button>
        <Button variant="secondary" disabled={exporting} onClick={() => void exportEntity("accounts", "json")}>
          {t(lang, "data.kindAccounts")} JSON
        </Button>
      </div>
      <div className="btn-row">
        <Button variant="secondary" disabled={backingUp} onClick={() => void backupDb()}>
          {t(lang, "data.backupDb")}
        </Button>
        <Button variant="secondary" disabled={backingUp} onClick={() => void restoreDb()}>
          {t(lang, "data.restoreDb")}
        </Button>
      </div>
      <Row label={t(lang, "set.autoBackup")} hint={t(lang, "set.hintAutoBackup")}>
        <Toggle
          checked={settings.auto_backup_enabled}
          onChange={(v) => apply({ auto_backup_enabled: v })}
        />
      </Row>
      <p className="field-note">{t(lang, "data.note")}</p>
      <div className="background-section">
        <div className="background-head">
          <span>{t(lang, "data.autoExportLabel")}</span>
        </div>
        <Row label={t(lang, "set.autoExport")} hint={t(lang, "set.hintAutoExport")}>
          <Toggle
            checked={settings.auto_export_enabled}
            onChange={(v) => apply({ auto_export_enabled: v })}
          />
        </Row>
        <Row label={t(lang, "set.interval")}>
          <Select
            value={String(settings.auto_export_interval_seconds)}
            onChange={(v) => apply({ auto_export_interval_seconds: Number(v) || 300 })}
            options={AUTO_EXPORT_INTERVALS.map((i) => ({ ...i, label: t(lang, i.label) }))}
          />
        </Row>
        <Row label={t(lang, "set.format")}>
          <Select
            value={settings.auto_export_format}
            onChange={(v) => apply({ auto_export_format: v as "csv" | "json" })}
            options={[
              { value: "csv", label: "CSV" },
              { value: "json", label: "JSON" },
            ]}
          />
        </Row>
        <Row label={t(lang, "set.targetFile")} hint={settings.auto_export_path || t(lang, "set.notSet")}>
          <Button variant="secondary" className="capture-btn" onClick={() => void pickAutoExportPath()}>
          {t(lang, "common.browse")}
          </Button>
        </Row>
      </div>
    </Card>
  );
}

function AboutCard({ lang = "zh" }: { lang?: string }) {
  const L = normalizeLang(lang);
  return (
    <Card title={t(L, "set.about")}>
      <p className="field-note">{t(L, "set.aboutText")}</p>
    </Card>
  );
}

export function Settings({ app }: { app: AppStateApi }) {
  const { settings, hasKey, proxy } = app;
  const [draft, setDraft] = useState<AppSettings>(settings);
  const saveTimer = useRef<number | undefined>(undefined);
  const lang = normalizeLang(draft.language);

  useEffect(() => setDraft(settings), [settings]);

  /** Apply instantly (toggles / selects): update UI and save right away. */
  const apply = (p: Partial<AppSettings>) => {
    const next = { ...draft, ...p };
    setDraft(next);
    void app.saveSettings(next);
  };

  /** Text fields: update UI now, save after a short debounce. */
  const applyDebounced = (p: Partial<AppSettings>) => {
    const next = { ...draft, ...p };
    setDraft(next);
    window.clearTimeout(saveTimer.current);
    saveTimer.current = window.setTimeout(() => void app.saveSettings(next), 500);
  };

  useEffect(
    () => () => {
      window.clearTimeout(saveTimer.current);
    },
    [],
  );

  return (
    <div className="page settings-page">
      <UsageTrackingCard app={app} />
      <ApiSection app={app} hasKey={hasKey} lang={lang} />
      <AccountsSection app={app} />
      <ProvidersSection app={app} />
      <SubscriptionsSection app={app} />

      <Card title={t(lang, "set.refresh")}>
        <Row label={t(lang, "set.autoRefresh")}>
          <Toggle checked={draft.auto_refresh} onChange={(v) => apply({ auto_refresh: v })} />
        </Row>
        <Row label={t(lang, "set.interval")}>
          <Select value={String(draft.refresh_interval_minutes)} onChange={(v) => apply({ refresh_interval_minutes: Number(v) })} options={INTERVALS} />
        </Row>
        <Row label={t(lang, "set.adaptiveRefresh")} hint={t(lang, "set.hintAdaptive")}>
          <Toggle checked={draft.adaptive_refresh} onChange={(v) => apply({ adaptive_refresh: v })} />
        </Row>
      </Card>

      <Card title={t(lang, "set.window")}>
        <Row label={t(lang, "set.windowSize")} hint={t(lang, "set.hintWindowSize")}>
          <div className="shape-buttons">
            {(["compact", "normal", "expanded"] as const).map((size) => (
              <button
                key={size}
                type="button"
                className={`shape-btn ${(draft.window_size || "normal") === size ? "active" : ""}`}
                onClick={() => apply({ window_size: size })}
              >
                {size === "compact" ? "Compact" : size === "normal" ? "Normal" : "Expanded"}
              </button>
            ))}
          </div>
        </Row>
        <Row label={t(lang, "set.alwaysOnTop")}>
          <Toggle checked={draft.always_on_top} onChange={(v) => apply({ always_on_top: v })} />
        </Row>
        <Row
          label={t(lang, "set.opacity")}
          hint={t(lang, "set.opacityHint").replace("{pct}", String(Math.round(draft.opacity * 100)))}
        >
          <input
            type="range"
            min={0.6}
            max={1}
            step={0.05}
            value={draft.opacity}
            onChange={(e) => {
              const v = Number(e.target.value);
              const next = { ...draft, opacity: v };
              setDraft(next);
              // Instant native preview (no full window re-apply, no proxy
              // restart) so the slider stays snappy.
              void app.setWindowOpacity(v);
              // Persist debounced — last value wins.
              window.clearTimeout(saveTimer.current);
              saveTimer.current = window.setTimeout(() => void app.saveSettings(next), 200);
            }}
            style={{ width: 140, accentColor: "var(--accent)" }}
          />
        </Row>
        <Row label={t(lang, "set.startWithWindows")}>
          <Toggle checked={draft.start_with_windows} onChange={(v) => apply({ start_with_windows: v })} />
        </Row>
        <Row label={t(lang, "set.minimizeToTray")} hint={t(lang, "set.hintMinimize")}>
          <Toggle checked={draft.minimize_to_tray} onChange={(v) => apply({ minimize_to_tray: v })} />
        </Row>
      </Card>

      <Card title={t(lang, "set.notifications")}>
        <Row label={t(lang, "set.lowBalanceWarn")}>
          <Toggle checked={draft.low_balance_warning_enabled} onChange={(v) => apply({ low_balance_warning_enabled: v })} />
        </Row>
        <Row label={t(lang, "set.warnThreshold")}>
          <TextField value={String(draft.low_balance_threshold)} onChange={(v) => applyDebounced({ low_balance_threshold: Number(v) || 0 })} />
        </Row>
        <Row label={t(lang, "set.criticalBalanceWarn")}>
          <Toggle checked={draft.critical_balance_warning_enabled} onChange={(v) => apply({ critical_balance_warning_enabled: v })} />
        </Row>
        <Row label={t(lang, "set.criticalThreshold")}>
          <TextField value={String(draft.critical_balance_threshold)} onChange={(v) => applyDebounced({ critical_balance_threshold: Number(v) || 0 })} />
        </Row>
        <Row label={t(lang, "set.usageWarn")} hint={t(lang, "set.hintUsageWarn")}>
          <Toggle checked={draft.usage_warning_enabled} onChange={(v) => apply({ usage_warning_enabled: v })} />
        </Row>
        <Row label={t(lang, "set.todayThreshold")}>
          <TextField value={String(draft.usage_warning_tokens)} onChange={(v) => applyDebounced({ usage_warning_tokens: Number(v) || 0 })} />
        </Row>
        <Row label={t(lang, "set.showNotifications")}>
          <Toggle checked={draft.show_notifications} onChange={(v) => apply({ show_notifications: v })} />
        </Row>
      </Card>

      <Card title={t(lang, "set.tray")}>
        <Row label={t(lang, "set.trayDisplay")} hint={t(lang, "set.hintTray")}>
          <Select
            value={draft.tray_metric || "tokens"}
            onChange={(v) => apply({ tray_metric: v as AppSettings["tray_metric"] })}
            options={[
              { value: "tokens", label: t(lang, "set.trayTokensCost") },
              { value: "cost", label: t(lang, "set.trayCost") },
              { value: "balance", label: "Balance" },
              { value: "quota", label: t(lang, "set.trayQuota") },
            ]}
          />
        </Row>
      </Card>

      <Card title={t(lang, "set.budget")}>
        <Row label={t(lang, "set.monthlyBudget")} hint={t(lang, "set.hintBudget")}>
          <TextField
            value={String(draft.monthly_budget)}
            onChange={(v) => applyDebounced({ monthly_budget: Number(v) || 0 })}
          />
        </Row>
        <Row label={t(lang, "set.weeklyBudget")} hint={t(lang, "set.hintBudget")}>
          <TextField
            value={String(draft.weekly_budget)}
            onChange={(v) => applyDebounced({ weekly_budget: Number(v) || 0 })}
          />
        </Row>
      </Card>

      <Card title={t(lang, "set.appearance")}>
        <Row label={t(normalizeLang(draft.language), "set.language")} hint={t(lang, "set.languageHint")}>
          <Select
            value={draft.language || "zh"}
            onChange={(v) => apply({ language: v })}
            options={LANGS.map((l) => ({ value: l.value, label: l.label }))}
          />
        </Row>
        <Row label={t(lang, "set.displayCurrency")} hint={t(lang, "set.hintCurrency")}>
          <Select
            value={draft.currency || "CNY"}
            onChange={(v) => apply({ currency: v })}
            options={CURRENCIES.map((c) => ({ value: c, label: c }))}
          />
        </Row>
        <Row label={t(lang, "set.theme")}>
          <Select
            value={draft.theme}
            onChange={(v) => {
              const theme = v as AppSettings["theme"];
              apply({ theme });
              applyThemeNow(theme);
            }}
            options={THEMES}
          />
        </Row>
        <Row label={t(lang, "set.customTheme")} hint={t(lang, "set.hintTheme")}>
          <CustomThemeEditor
            json={draft.custom_theme_json}
            onChange={(nextJson) => apply({ custom_theme_json: nextJson })}
            lang={lang}
          />
        </Row>
        <BackgroundSection app={app} settings={draft} apply={apply} applyDebounced={applyDebounced} lang={lang} />
      </Card>

      <Card title={t(lang, "set.dashboard")}>
        <DashboardModulesSection settings={draft} apply={apply} lang={lang} />
      </Card>

      <Card title={t(lang, "set.proxyTitle")}>
        <Row
          label={t(lang, "set.enableProxy")}
          hint={t(lang, "set.hintProxy").replace("{port}", String(draft.proxy_port))}
        >
          <Toggle checked={draft.proxy_enabled} onChange={(v) => apply({ proxy_enabled: v })} />
        </Row>
        <Row label={t(lang, "set.port")}>
          <TextField value={String(draft.proxy_port)} onChange={(v) => applyDebounced({ proxy_port: Number(v) || 0 })} />
        </Row>
      <p className="field-note">
        {t(lang, "set.proxyStatus")}: {proxy?.running ? t(lang, "set.proxyStatusRunning").replace("{port}", String(proxy?.port)) : t(lang, "set.proxyStatusStopped")}
        {proxy?.running ? t(lang, "set.proxyRestartRunning") : t(lang, "set.proxyRestartStopped")}
      </p>
      </Card>

      <PricingSection app={app} />
      <ModelCorrectionSection app={app} />
      <UpdateSection settings={draft} applyDebounced={applyDebounced} />
      <Card title={t(lang, "set.httpApiTitle")}>
        <Row label={t(lang, "set.enable")} hint={t(lang, "set.hintHttpEnable")}>
          <Toggle
            checked={draft.http_api_enabled}
            onChange={(v) => apply({ http_api_enabled: v })}
          />
        </Row>
        <Row label={t(lang, "set.port")}>
          <TextField
            value={String(draft.http_api_port)}
            onChange={(v) => applyDebounced({ http_api_port: Number(v) || 17321 })}
          />
        </Row>
        <Row label={t(lang, "set.accessSecret")} hint={t(lang, "set.hintSecret")}>
          <TextField
            value={draft.http_api_secret}
            onChange={(v) => applyDebounced({ http_api_secret: v })}
            placeholder={t(lang, "set.optional")}
          />
        </Row>
      <p className="field-note">{t(lang, "set.httpApiNote")}</p>
      </Card>
      <HubSyncCard settings={draft} applyDebounced={applyDebounced} />
      <AboutCard lang={lang} />
      <DataSection app={app} settings={draft} apply={apply} lang={lang} />
    </div>
  );
}

function HubSyncCard({
  settings,
  applyDebounced,
}: {
  settings: AppSettings;
  applyDebounced: (p: Partial<AppSettings>) => void;
}) {
  const lang = normalizeLang(settings.language);
  const [device, setDevice] = useState<DeviceInfo | null>(null);
  const [deviceName, setDeviceName] = useState("");
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<SnapshotResult | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    void api.getDeviceInfo().then((d) => {
      setDevice(d);
      setDeviceName(d.name);
    });
  }, []);
  const run = async (mode: "push" | "pull") => {
    if (!settings.hub_url.trim()) {
    setError(t(lang, "set.hubUrlRequired"));
      return;
    }
    setBusy(true);
    setError("");
    setResult(null);
    try {
      const r =
        mode === "push"
          ? await api.hubPush(settings.hub_url.trim(), settings.hub_secret.trim() || undefined)
          : await api.hubPull(settings.hub_url.trim(), settings.hub_secret.trim() || undefined);
      setResult(r);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  };
  const rename = async () => {
    if (!deviceName.trim()) return;
    try {
      await api.setDeviceName(deviceName.trim());
      const d = await api.getDeviceInfo();
      setDevice(d);
      setError("");
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  return (
    <Card title={t(lang, "set.hub")}>
      <p className="field-note">
        {t(lang, "set.hubIntro")}
      </p>
      <div className="btn-row">
        <TextField
          value={settings.hub_url}
          onChange={(v) => applyDebounced({ hub_url: v })}
          placeholder={t(lang, "set.hubUrlPlaceholder")}
        />
        <TextField
          value={settings.hub_secret}
          onChange={(v) => applyDebounced({ hub_secret: v })}
          placeholder={t(lang, "set.hubSecretPlaceholder")}
        />
      </div>
      <Row
        label={t(lang, "set.autoSync")}
        hint={t(lang, "set.autoSyncHint")}
      >
        <TextField
          value={String(settings.hub_sync_minutes)}
          onChange={(v) => applyDebounced({ hub_sync_minutes: Number(v) || 0 })}
          placeholder="0"
        />
      </Row>
      <div className="btn-row">
        <Button variant="secondary" disabled={busy} onClick={() => void run("push")}>
          {busy ? t(lang, "set.syncing") : t(lang, "set.syncPush")}
        </Button>
        <Button variant="secondary" disabled={busy} onClick={() => void run("pull")}>
          {busy ? t(lang, "set.syncing") : t(lang, "set.syncPull")}
        </Button>
      </div>
      {result && (
        <p className="test-result ok">
          {t(lang, "set.hubDone").replace("{n}", String(result.records)).replace("{m}", String(result.skipped_records)).replace("{p}", String(result.pricing))}
        </p>
      )}
      {error && <p className="test-result err">{error}</p>}
      <div className="background-section">
        <div className="background-head">
          <span>{t(lang, "set.localDevice")}</span>
        </div>
        {device && (
          <p>
            {t(lang, "set.deviceId").replace("{id}", device.id).replace("{v}", device.version ?? "")}
          </p>
        )}
        <div className="btn-row">
          <TextField value={deviceName} onChange={setDeviceName} placeholder={t(lang, "set.deviceNamePlaceholder")} />
          <Button variant="secondary" className="capture-btn" onClick={() => void rename()}>
            {t(lang, "set.saveDeviceName")}
          </Button>
        </div>
      </div>
    </Card>
  );
}

function BackgroundSection({
  app,
  settings,
  apply,
  applyDebounced,
  lang,
}: {
  app: AppStateApi;
  settings: AppSettings;
  apply: (p: Partial<AppSettings>) => void;
  lang: Lang;
  applyDebounced: (p: Partial<AppSettings>) => void;
}) {
  const [picking, setPicking] = useState(false);
  const pick = async () => {
    setPicking(true);
    try {
      const path = await open({
        title: t(lang, "set.bgPickerTitle"),
        multiple: false,
        directory: false,
        filters: [
          { name: "Images", extensions: ["png", "jpg", "jpeg", "webp"] },
        ],
      });
      if (typeof path === "string") {
        await app.setBackgroundImage(path);
      }
    } catch (e) {
      app.pushToast({ kind: "error", text: t(lang, "set.bgPickFail").replace("{msg}", e instanceof Error ? e.message : String(e)) });
    } finally {
      setPicking(false);
    }
  };
  return (
    <div className="background-section">
      <div className="background-head">
        <span>{t(lang, "set.bgTitle")}</span>
        <span className="background-actions">
          <Button variant="secondary" className="capture-btn" disabled={picking} onClick={() => void pick()}>
            {t(lang, "set.bgChoose")}
          </Button>
          <Button
            variant="secondary"
            className="capture-btn"
            disabled={!settings.bg_image}
            onClick={() => void app.clearBackgroundImage()}
          >
            {t(lang, "set.bgRemove")}
          </Button>
        </span>
      </div>
      <div className="background-controls">
        <label className="range-row">
          <span>{t(lang, "set.bgOpacity").replace("{pct}", String(Math.round(settings.bg_opacity * 100)))}</span>
          <input
            type="range"
            min={0.2}
            max={1}
            step={0.05}
            value={settings.bg_opacity}
            onChange={(e) => apply({ bg_opacity: Number(e.target.value) })}
          />
        </label>
        <label className="range-row">
          <span>{t(lang, "set.bgBlur").replace("{n}", String(settings.bg_blur))}</span>
          <input
            type="range"
            min={0}
            max={24}
            step={1}
            value={settings.bg_blur}
            onChange={(e) => applyDebounced({ bg_blur: Number(e.target.value) })}
          />
        </label>
        <label className="range-row">
          <span>{t(lang, "set.bgBrightness").replace("{pct}", String(Math.round(settings.bg_brightness * 100)))}</span>
          <input
            type="range"
            min={0.3}
            max={1.5}
            step={0.05}
            value={settings.bg_brightness}
            onChange={(e) => applyDebounced({ bg_brightness: Number(e.target.value) })}
          />
        </label>
        <label className="range-row">
          <span>{t(lang, "set.bgFit")}</span>
          <Select
            value={settings.bg_fit}
            onChange={(v) => apply({ bg_fit: v as AppSettings["bg_fit"] })}
            options={[
              { value: "cover", label: t(lang, "set.bgFitCover") },
              { value: "contain", label: t(lang, "set.bgFitContain") },
              { value: "fill", label: t(lang, "set.bgFitFill") },
            ]}
          />
        </label>
      </div>
    </div>
  );
}
