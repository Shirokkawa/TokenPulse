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
  { value: "30", label: "30 秒" },
  { value: "60", label: "1 分钟" },
  { value: "300", label: "5 分钟" },
  { value: "600", label: "10 分钟" },
  { value: "1800", label: "30 分钟" },
  { value: "3600", label: "60 分钟" },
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
  { key: "accent", label: "强调色", cssVar: "--accent" },
  { key: "bg", label: "背景", cssVar: "--bg" },
  { key: "card", label: "卡片", cssVar: "--bg-card" },
  { key: "text", label: "文字", cssVar: "--text" },
  { key: "text_dim", label: "次要文字", cssVar: "--text-dim" },
  { key: "border", label: "边框", cssVar: "--border" },
  { key: "ok", label: "成功", cssVar: "--ok" },
  { key: "warn", label: "警告", cssVar: "--warn" },
  { key: "err", label: "错误", cssVar: "--err" },
];

const OVERVIEW_MODULE_DEFS = [
  { key: "provider", label: "Provider 状态" },
  { key: "balance", label: "余额" },
  { key: "usage", label: "今日 / 本月用量" },
  { key: "cost", label: "费用" },
  { key: "top_recent", label: "Top Models / 最近活动" },
  { key: "budget", label: "预算" },
  { key: "chart", label: "用量趋势图" },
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
}: {
  json: string;
  onChange: (nextJson: string) => void;
}) {
  const colors = parseCustomTheme(json);
  const set = (key: string, value: string) => {
    const next = { ...parseCustomTheme(json), [key]: value };
    onChange(JSON.stringify(next));
  };
  return (
    <div className="custom-theme-editor">
      {CUSTOM_THEME_FIELDS.map((f) => (
        <label key={f.key} className="color-field" title={f.cssVar}>
          <span>{f.label}</span>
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
        title="清除自定义主题"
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
}: {
  settings: AppSettings;
  apply: (p: Partial<AppSettings>) => void;
}) {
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
        <span>主页模块（显示 / 顺序）</span>
      </div>
      <div className="module-editor">
        {OVERVIEW_MODULE_DEFS.map((m) => {
          const on = enabled.has(m.key);
          const idx = modules.indexOf(m.key);
          return (
            <div key={m.key} className={`module-row ${on ? "" : "module-off"}`}>
              <span className="module-label">{m.label}</span>
              <span className="module-arrows">
                <button
                  type="button"
                  className="icon-btn"
                  disabled={!on || idx <= 0}
                  onClick={() => move(m.key, -1)}
                  title="上移"
                >
                  ↑
                </button>
                <button
                  type="button"
                  className="icon-btn"
                  disabled={!on || idx >= modules.length - 1}
                  onClick={() => move(m.key, 1)}
                  title="下移"
                >
                  ↓
                </button>
              </span>
              <Toggle checked={on} onChange={(v) => toggle(m.key, v)} label={`显示 ${m.label}`} />
            </div>
          );
        })}
      </div>
      <p className="field-note">隐藏的模块不会再出现在主页；调整后立即生效并保存。</p>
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
        message: `检查失败：${e instanceof Error ? e.message : String(e)}`,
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
          {checking ? "检查中…" : "检查更新"}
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
              去下载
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

function ApiSection({ app, hasKey }: { app: AppStateApi; hasKey: boolean }) {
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
            placeholder={hasKey ? "••••••••••••（已保存）" : "sk-xxxxxxxxxxxxxxxx"}
          />
          <button
            type="button"
            className="icon-btn"
            onClick={() => setShow((v) => !v)}
            title={show ? "隐藏" : "显示"}
          >
            {show ? <EyeOff size={14} /> : <Eye size={14} />}
          </button>
        </div>
        {hasKey && !key && <p className="field-note">已保存 Key（出于安全，不在此显示）</p>}
      </div>

      <div className="btn-row">
        <Button variant="secondary" disabled={testing} onClick={() => void runTest()} title="检查 Key 是否有效并查询余额">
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
    app.pushToast({ kind: "success", text: "价格表已保存" });
  };

  return (
    <Card
      title="Pricing"
      right={
        <button
          type="button"
          className="icon-btn"
          title="新增价格项"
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
      <p className="field-note">
        价格单位：/ 1,000,000 tokens。Example 价格仅为示例，不会当作真实成本；添加或编辑价格后 Cost 才会显示（Estimated）。
      </p>
      <div className="pricing-list">
        {rows.map((r, i) => (
          <div key={i} className="pricing-row">
            <TextField value={r.model} onChange={(v) => update(i, { model: v })} placeholder="模型名" />
            <TextField value={String(r.input_cache_hit)} onChange={(v) => update(i, { input_cache_hit: Number(v) || 0 })} placeholder="Hit" title="Input Cache Hit" />
            <TextField value={String(r.input_cache_miss)} onChange={(v) => update(i, { input_cache_miss: Number(v) || 0 })} placeholder="Miss" title="Input Cache Miss" />
            <TextField value={String(r.output)} onChange={(v) => update(i, { output: Number(v) || 0 })} placeholder="Out" title="Output" />
            <Select
              value={r.currency || "CNY"}
              onChange={(v) => update(i, { currency: v })}
              options={CURRENCIES.map((c) => ({ value: c, label: c }))}
              title="计价货币"
            />
            <select
              className="select basis-select"
              title="价格来源：official=官方（Exact），custom=你配置（Estimated），example=示例（不计成本）"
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
              label="启用该价格"
            />
            <button type="button" className="icon-btn danger" title="删除" onClick={() => setRows((rs) => rs.filter((_, idx) => idx !== i))}>
              <Trash2 size={14} />
            </button>
          </div>
        ))}
      </div>
      <details className="capture-tool-advanced">
        <summary>Advanced / Details</summary>
        <ul>
          <li>official = 官方价格（Exact）；custom = 你配置的价格（Estimated）；example = 示例价（不启用）</li>
          <li>provider_id 与 basis 决定成本是否可计算；无可靠汇率时按原始货币显示。</li>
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
          title="重新读取本地 transcript 并解析历史记录的 Provider/模型"
        >
          {backfilling ? "重新解析中…" : "重新解析历史数据"}
        </Button>
        <Button variant="primary" disabled={saving} onClick={() => void saveRows()}>
          <Save size={13} /> Save Pricing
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
      app.pushToast({ kind: "warning", text: "请输入 API Key" });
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
      <p className="field-note">
        同一 Provider 可配置多个账号（每个账号独立保存 API Key 到凭据管理器）；活跃账号用于余额与本地代理。
      </p>
      <p className="account-tag">
        当前活跃账号：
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
              <span className="capture-tool-status">{a.has_key ? "有 Key" : "无 Key"}</span>
              {a.is_active && <span className="capture-tool-method">活跃</span>}
            </div>
            <div className="capture-tool-actions">
              {!a.is_active && (
                <Button variant="secondary" className="capture-btn" onClick={() => void app.setActiveAccount(a.id)}>
                  设为活跃
                </Button>
              )}
              {a.id !== "default" && (
                <Button variant="danger" className="capture-btn" onClick={() => void app.removeAccount(a.id)}>
                  删除
                </Button>
              )}
            </div>
          </div>
        ))}
      </div>
      <div className="btn-row">
        <TextField value={name} onChange={setName} placeholder="账号名（如 Work）" />
        <TextField value={key} onChange={setKey} type="password" placeholder="DeepSeek API Key" />
        <Button variant="primary" disabled={busy} onClick={() => void add()}>
          添加账号
        </Button>
      </div>
    </Card>
  );
}

function ProvidersSection({ app }: { app: AppStateApi }) {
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
        当前完整接入（余额 / 代理）仅 DeepSeek。自定义 OpenAI-Compatible Provider 用于本地捕获、价格与模型统计；余额 / 配额接入留待后续版本，不会假装支持。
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
                  {p.enabled ? "已启用" : "已停用"}
                </span>
                <span className="capture-tool-method">
                  {p.api_type === "deepseek" ? "DeepSeek" : "OpenAI-Compatible"}
                </span>
                {isCustom && (
                  <span className={`dot ${hasKey ? "st-ok" : "st-muted"}`} />
                )}
                {isCustom && (
                  <span className="capture-tool-status">
                    {hasKey ? "Key 已配置" : "Key 未配置"}
                  </span>
                )}
              </div>
              {editing ? (
                <div className="btn-row">
                  <TextField value={editName} onChange={setEditName} placeholder="名称" />
                  <TextField value={editBaseUrl} onChange={setEditBaseUrl} placeholder="Base URL" />
                  <TextField value={editModel} onChange={setEditModel} placeholder="默认模型" />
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
                    保存
                  </Button>
                  <Button variant="ghost" className="capture-btn" onClick={() => setEditingId(null)}>
                    取消
                  </Button>
                </div>
              ) : (
                <div className="capture-tool-detail">
                  <div>
                    {p.base_url}
                    {p.default_model ? ` · 默认模型 ${p.default_model}` : ""}
                  </div>
                  {stat && (
                    <div>
                      {formatTokens(stat.total_tokens)} tokens ·{" "}
                      {stat.requests.toLocaleString()} 请求
                      {stat.last_used_at ? ` · 最近 ${formatAgo(stat.last_used_at)}` : ""}
                    </div>
                  )}
                  <div>
                    能力：余额{" "}
                    {p.api_type === "deepseek" ? "支持" : "未接入"} · 本地捕获 支持 · 价格 可配置
                  </div>
                  {isCustom && testResult[p.id] && (
                    <div className={testResult[p.id].ok ? "cap-note-ok" : "cap-note-err"}>
                      {testResult[p.id].message}
                    </div>
                  )}
                  {isCustom && modelCount[p.id] !== undefined && (
                    <div className="cap-note-ok">
                      已从该 Provider 拉取 {modelCount[p.id]} 个模型到 Pricing（默认停用，需定价后才会计算成本）
                    </div>
                  )}
                  {isCustom && keyOpen[p.id] && (
                    <div className="btn-row">
                      <TextField
                        type="password"
                        value={keyInput[p.id] ?? ""}
                        onChange={(v) => setKeyInput((s) => ({ ...s, [p.id]: v }))}
                        placeholder="粘贴 API Key（仅保存到 Windows 凭据管理器）"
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
                        保存
                      </Button>
                      <Button
                        variant="ghost"
                        className="capture-btn"
                        disabled={busyKey[p.id]}
                        onClick={() => setKeyOpen((s) => ({ ...s, [p.id]: false }))}
                      >
                        取消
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
                          清除 Key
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
                  label="启用/停用"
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
                      配置 Key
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
                      {busyTest[p.id] ? "测试中…" : "测试连接"}
                    </Button>
                    <Button
                      variant="secondary"
                      className="capture-btn"
                      disabled={busyModels[p.id] || !hasKey}
                      title={hasKey ? "拉取模型列表并写入 Pricing" : "请先配置 API Key"}
                      onClick={async () => {
                        setBusyModels((s) => ({ ...s, [p.id]: true }));
                        const models = await app.refreshCustomProviderModels(p.id);
                        setBusyModels((s) => ({ ...s, [p.id]: false }));
                        if (models) {
                          setModelCount((s) => ({ ...s, [p.id]: models.length }));
                        }
                      }}
                    >
                      {busyModels[p.id] ? "拉取中…" : "拉取模型"}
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
                      编辑
                    </Button>
                    <Button
                      variant="danger"
                      className="capture-btn"
                      onClick={() => void app.removeProvider(p.id)}
                    >
                      删除
                    </Button>
                  </>
                )}
              </div>
            </div>
          );
        })}
      </div>
      <div className="btn-row">
        <TextField value={name} onChange={setName} placeholder="名称（如 My LLM）" />
        <TextField
          value={baseUrl}
          onChange={setBaseUrl}
          placeholder="Base URL（如 https://api.example.com/v1）"
        />
        <TextField value={defaultModel} onChange={setDefaultModel} placeholder="默认模型（可选）" />
        <Button
          variant="primary"
          disabled={busy || !name.trim() || !baseUrl.trim()}
          onClick={() => void add()}
        >
          添加 Provider
        </Button>
      </div>
      <details className="capture-tool-advanced">
        <summary>Advanced / Details</summary>
        <ul>
          <li>openai_compatible = 遵循 OpenAI Chat Completions 协议的服务</li>
          <li>Responses API / Anthropic Messages 尚未接入，不会显示为“可自动配置”</li>
          <li>自定义 Provider 的 API Key 只写入 Windows 凭据管理器，绝不写入数据库或日志</li>
          <li>“测试连接”先请求 GET /models；服务未提供 /models 时，若已配置默认模型则改用最小 Chat 请求验证</li>
          <li>“拉取模型”会把模型列表写入 Pricing（默认停用、价格为 0，不会产生虚假 ¥0 成本；需手动定价后才会计算费用）</li>
          <li>代理（Proxy）目前仍只转发 DeepSeek；自定义 Provider 的成本来自本地转录捕获 + Pricing 定价</li>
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
        手动记录每个 AI 账号的订阅价格与续费日，并对比当月实际用量成本（回本倍数 = 用量成本 / 订阅价格）。数据仅本机保存。
      </p>
      <div className="capture-tools">
        {app.subscriptions.length === 0 && (
          <p className="empty-note">还没有订阅记录。添加后即可看到续费倒计时与回本倍数。</p>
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
                  <TextField value={ePlan} onChange={setEPlan} placeholder="订阅名" />
                  <TextField value={ePrice} onChange={setEPrice} placeholder="价格" />
                  <Select
                    value={eCurrency}
                    onChange={setECurrency}
                    options={CURRENCIES.map((c) => ({ value: c, label: c }))}
                  />
                  <TextField value={eRenewal} onChange={setERenewal} placeholder="续费日 YYYY-MM-DD" />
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
                    保存
                  </Button>
                  <Button variant="ghost" className="capture-btn" onClick={() => setEditingId(null)}>
                    取消
                  </Button>
                </div>
              ) : (
                <div className="capture-tool-detail">
                  <div>
                    {s.renewal_date ? `续费 ${s.renewal_date}` : "无续费日"}
                    {remain != null && (
                      <span>
                        （{remain > 0 ? `剩 ${remain} 天` : remain === 0 ? "今天" : `已过 ${-remain} 天`}）
                      </span>
                    )}
                    {s.duration_days ? ` · ${s.duration_days} 天` : ""}
                  </div>
                  <div>
                    当月用量成本：{formatMoney(s.month_usage_cost, s.month_usage_currency)}
                    {s.break_even_multiple != null && (
                      <>
                        {" "}· 回本倍数 <strong>×{s.break_even_multiple.toFixed(2)}</strong>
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
                  编辑
                </Button>
                <Button
                  variant="danger"
                  className="capture-btn"
                  onClick={() => void app.removeSubscription(s.id)}
                >
                  删除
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
        <TextField value={plan} onChange={setPlan} placeholder="订阅名（如 Pro）" />
        <TextField value={price} onChange={setPrice} placeholder="价格" />
        <Select
          value={currency}
          onChange={setCurrency}
          options={CURRENCIES.map((c) => ({ value: c, label: c }))}
        />
        <TextField value={renewal} onChange={setRenewal} placeholder="续费日 YYYY-MM-DD" />
        <TextField value={duration} onChange={setDuration} placeholder="时长天数" />
        <Button variant="primary" disabled={!plan.trim()} onClick={() => void add()}>
          添加订阅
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
}) {
  const lang = normalizeLang(settings.language);
  const [exporting, setExporting] = useState(false);
  const [snapshotting, setSnapshotting] = useState(false);
  const [backingUp, setBackingUp] = useState(false);

  const exportAs = async (format: "csv" | "json") => {
    setExporting(true);
    try {
      const path = await save({
        title: `导出 Usage 记录 (${format.toUpperCase()})`,
        defaultPath: `deepseek-usage.${format}`,
        filters: [{ name: format.toUpperCase(), extensions: [format] }],
      });
      if (path) {
        const res = await api.exportUsage(path, format);
        app.pushToast({ kind: "success", text: `已导出 ${res.records} 条记录` });
      }
    } catch (e) {
      app.pushToast({ kind: "error", text: `导出失败：${e instanceof Error ? e.message : e}` });
    } finally {
      setExporting(false);
    }
  };

  const exportIncremental = async (format: "csv" | "json") => {
    setExporting(true);
    try {
      const path = await save({
        title: `增量导出 Usage 记录 (${format.toUpperCase()})`,
        defaultPath: `tokenpulse-usage-incremental.${format}`,
        filters: [{ name: format.toUpperCase(), extensions: [format] }],
      });
      if (path) {
        const res = await api.exportUsageIncremental(path, format);
        if (res.skipped) {
          app.pushToast({ kind: "info", text: "没有新增记录，未重写文件" });
        } else {
          app.pushToast({ kind: "success", text: `已增量导出 ${res.records} 条新记录` });
        }
      }
    } catch (e) {
      app.pushToast({ kind: "error", text: `增量导出失败：${e instanceof Error ? e.message : e}` });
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
        title: `导出 ${kind} (${format.toUpperCase()})`,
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
          text: `已导出 ${res.records} 条 ${kind} 数据`,
        });
      }
    } catch (e) {
      app.pushToast({
        kind: "error",
        text: `导出 ${kind} 失败：${e instanceof Error ? e.message : e}`,
      });
    } finally {
      setExporting(false);
    }
  };

  const clearHistory = async () => {
    const ok = await ask("此操作将永久删除本地全部 Usage 历史记录，确定继续？", {
      title: "确认删除",
      kind: "warning",
      okLabel: "删除",
      cancelLabel: "取消",
    });
    if (!ok) return;
    try {
      await api.clearUsageHistory();
      app.pushToast({ kind: "info", text: "Usage 历史已清空" });
      void app.refreshAll();
    } catch (e) {
      app.pushToast({ kind: "error", text: `删除失败：${e instanceof Error ? e.message : e}` });
    }
  };

  const exportSnapshot = async () => {
    setSnapshotting(true);
    try {
      const path = await save({
        title: "导出 TokenPulse 本地快照",
        defaultPath: "tokenpulse-snapshot.json",
        filters: [{ name: "JSON", extensions: ["json"] }],
      });
      if (path) {
        const res = await api.exportSnapshot(path);
        app.pushToast({
          kind: "success",
          text: `快照已导出：${res.records} 条用量、${res.pricing} 条价格（不含 API Key 与聊天正文）`,
        });
      }
    } catch (e) {
      app.pushToast({ kind: "error", text: `快照导出失败：${e instanceof Error ? e.message : e}` });
    } finally {
      setSnapshotting(false);
    }
  };

  const importSnapshot = async () => {
    const ok = await ask(
      "导入会按 request_id 去重，只补充缺失的用量记录和价格，不会删除或覆盖任何现有数据。继续？",
      { title: "导入本地快照", kind: "warning", okLabel: "导入", cancelLabel: "取消" },
    );
    if (!ok) return;
    setSnapshotting(true);
    try {
      const path = await open({
        title: "选择 TokenPulse 快照",
        multiple: false,
        directory: false,
        filters: [{ name: "JSON", extensions: ["json"] }],
      });
      if (typeof path === "string") {
        const res = await api.importSnapshot(path);
        app.pushToast({
          kind: res.records > 0 ? "success" : "info",
          text: `快照导入完成：新增 ${res.records} 条用量（跳过 ${res.skipped_records} 条重复）、${res.pricing} 条价格`,
        });
        void app.refreshAll();
      }
    } catch (e) {
      app.pushToast({ kind: "error", text: `快照导入失败：${e instanceof Error ? e.message : e}` });
    } finally {
      setSnapshotting(false);
    }
  };

  const backupDb = async () => {
    setBackingUp(true);
    try {
      const path = await save({
        title: "备份 TokenPulse 数据库",
        defaultPath: `tokenpulse-backup-${new Date().toISOString().slice(0, 10)}.db`,
        filters: [{ name: "SQLite", extensions: ["db"] }],
      });
      if (path) {
        await api.backupDatabase(path);
        app.pushToast({ kind: "success", text: "数据库已备份" });
      }
    } catch (e) {
      app.pushToast({ kind: "error", text: `备份失败：${e instanceof Error ? e.message : e}` });
    } finally {
      setBackingUp(false);
    }
  };

  const restoreDb = async () => {
    const ok = await ask(
      "恢复会用所选备份替换当前数据库，并在下次启动时生效。当前数据库会先自动备份为 data.db.pre-restore-*。继续？",
      { title: "恢复数据库", kind: "warning", okLabel: "继续", cancelLabel: "取消" },
    );
    if (!ok) return;
    setBackingUp(true);
    try {
      const path = await open({
        title: "选择数据库备份",
        multiple: false,
        directory: false,
        filters: [{ name: "SQLite", extensions: ["db"] }],
      });
      if (typeof path === "string") {
        const msg = await api.restoreDatabase(path);
        app.pushToast({ kind: "info", text: msg });
      }
    } catch (e) {
      app.pushToast({ kind: "error", text: `恢复失败：${e instanceof Error ? e.message : e}` });
    } finally {
      setBackingUp(false);
    }
  };

  const pickAutoExportPath = async () => {
    try {
      const path = await save({
        title: "自动导出目标文件",
        defaultPath: "tokenpulse-usage.csv",
        filters: [
          { name: settings.auto_export_format === "json" ? "JSON" : "CSV", extensions: [settings.auto_export_format] },
        ],
      });
      if (path) apply({ auto_export_path: path });
    } catch (e) {
      app.pushToast({ kind: "error", text: `选择路径失败：${e instanceof Error ? e.message : e}` });
    }
  };

  return (
    <Card title={t(lang, "set.data")}>
      <div className="btn-row">
        <Button variant="secondary" disabled={exporting} onClick={() => void exportAs("csv")}>
          导出 CSV
        </Button>
        <Button variant="secondary" disabled={exporting} onClick={() => void exportAs("json")}>
          导出 JSON
        </Button>
        <Button variant="secondary" disabled={exporting} onClick={() => void exportIncremental("csv")}>
          增量 CSV
        </Button>
        <Button variant="secondary" disabled={exporting} onClick={() => void exportIncremental("json")}>
          增量 JSON
        </Button>
        <Button variant="danger" onClick={() => void clearHistory()}>
          清空用量历史
        </Button>
      </div>
      <div className="btn-row">
        <Button variant="secondary" disabled={snapshotting} onClick={() => void exportSnapshot()}>
          导出本地快照
        </Button>
        <Button variant="secondary" disabled={snapshotting} onClick={() => void importSnapshot()}>
          导入本地快照
        </Button>
      </div>
      <div className="btn-row">
        <Button variant="secondary" disabled={exporting} onClick={() => void exportEntity("sessions", "csv")}>
          会话 CSV
        </Button>
        <Button variant="secondary" disabled={exporting} onClick={() => void exportEntity("sessions", "json")}>
          会话 JSON
        </Button>
        <Button variant="secondary" disabled={exporting} onClick={() => void exportEntity("models", "csv")}>
          模型 CSV
        </Button>
        <Button variant="secondary" disabled={exporting} onClick={() => void exportEntity("models", "json")}>
          模型 JSON
        </Button>
      </div>
      <div className="btn-row">
        <Button variant="secondary" disabled={exporting} onClick={() => void exportEntity("costs", "csv")}>
          费用 CSV
        </Button>
        <Button variant="secondary" disabled={exporting} onClick={() => void exportEntity("costs", "json")}>
          费用 JSON
        </Button>
        <Button variant="secondary" disabled={exporting} onClick={() => void exportEntity("projects", "csv")}>
          项目 CSV
        </Button>
        <Button variant="secondary" disabled={exporting} onClick={() => void exportEntity("projects", "json")}>
          项目 JSON
        </Button>
      </div>
      <div className="btn-row">
        <Button variant="secondary" disabled={exporting} onClick={() => void exportEntity("subscriptions", "csv")}>
          订阅 CSV
        </Button>
        <Button variant="secondary" disabled={exporting} onClick={() => void exportEntity("subscriptions", "json")}>
          订阅 JSON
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
          账号 CSV
        </Button>
        <Button variant="secondary" disabled={exporting} onClick={() => void exportEntity("accounts", "json")}>
          账号 JSON
        </Button>
      </div>
      <div className="btn-row">
        <Button variant="secondary" disabled={backingUp} onClick={() => void backupDb()}>
          备份数据库
        </Button>
        <Button variant="secondary" disabled={backingUp} onClick={() => void restoreDb()}>
          恢复数据库（重启生效）
        </Button>
      </div>
      <Row label={t(lang, "set.autoBackup")} hint={t(lang, "set.hintAutoBackup")}>
        <Toggle
          checked={settings.auto_backup_enabled}
          onChange={(v) => apply({ auto_backup_enabled: v })}
        />
      </Row>
      <p className="field-note">
        数据保存在 %APPDATA%/DeepSeekMonitor/data.db（SQLite）。本地快照为纯 JSON
        metadata（不含 API Key、OAuth 或聊天正文），仅供你自己在多台设备间手动迁移，默认不上传任何数据。
      </p>
      <div className="background-section">
        <div className="background-head">
          <span>自动导出（增量）</span>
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
            options={AUTO_EXPORT_INTERVALS}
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
            选择文件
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
      <p className="field-note">
        TokenPulse — 本地优先的 AI 用量监控中心。仅在本机捕获与统计；不上传
        Prompt / 回复 / 源码 / 凭据；API Key 存于 Windows 凭据管理器；HTTP API 仅监听
        127.0.0.1。许可：MIT（见项目 LICENSE）。
      </p>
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
      <ApiSection app={app} hasKey={hasKey} />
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
          label="不透明度"
          hint={`${Math.round(draft.opacity * 100)}%（60%–100%，每 5% 一档）`}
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
              { value: "tokens", label: "今日 Tokens + Cost" },
              { value: "cost", label: "今日 Cost" },
              { value: "balance", label: "Balance" },
              { value: "quota", label: "预算使用 %" },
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
        <Row label={t(normalizeLang(draft.language), "set.language")} hint="界面语言（默认中文）">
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
          />
        </Row>
        <BackgroundSection app={app} settings={draft} apply={apply} applyDebounced={applyDebounced} />
      </Card>

      <Card title={t(lang, "set.dashboard")}>
        <DashboardModulesSection settings={draft} apply={apply} />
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
          当前状态：{proxy?.running ? `运行中 (127.0.0.1:${proxy.port})` : "未运行"}
          {proxy?.running ? "，修改端口后重启程序生效" : "，开启后重启程序生效"}
        </p>
      </Card>

      <PricingSection app={app} />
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
            placeholder="可选"
          />
        </Row>
        <p className="field-note">
          仅监听本机 127.0.0.1，不对外网开放；只返回用量统计，不返回任何聊天正文或凭据。
        </p>
      </Card>
      <HubSyncCard settings={draft} applyDebounced={applyDebounced} />
      <AboutCard lang={lang} />
      <DataSection app={app} settings={draft} apply={apply} />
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
      setError("请填写 Hub 地址");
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
        把本机用量元数据推送到另一个 TokenPulse 的 HTTP API（或从它拉取）。按 request_id
        去重，只同步用量元数据与价格，不上传任何正文/凭据。
      </p>
      <div className="btn-row">
        <TextField
          value={settings.hub_url}
          onChange={(v) => applyDebounced({ hub_url: v })}
          placeholder="Hub 地址，如 http://192.168.1.10:17321"
        />
        <TextField
          value={settings.hub_secret}
          onChange={(v) => applyDebounced({ hub_secret: v })}
          placeholder="密钥（可选）"
        />
      </div>
      <Row
        label="自动同步"
        hint="每隔 N 分钟从 Hub 拉取一次（0 = 关闭）"
      >
        <TextField
          value={String(settings.hub_sync_minutes)}
          onChange={(v) => applyDebounced({ hub_sync_minutes: Number(v) || 0 })}
          placeholder="0"
        />
      </Row>
      <div className="btn-row">
        <Button variant="secondary" disabled={busy} onClick={() => void run("push")}>
          {busy ? "同步中…" : "推送到 Hub"}
        </Button>
        <Button variant="secondary" disabled={busy} onClick={() => void run("pull")}>
          {busy ? "同步中…" : "从 Hub 拉取"}
        </Button>
      </div>
      {result && (
        <p className="test-result ok">
          完成：新增 {result.records} 条、跳过 {result.skipped_records} 条重复、价格{" "}
          {result.pricing} 条
        </p>
      )}
      {error && <p className="test-result err">{error}</p>}
      <div className="background-section">
        <div className="background-head">
          <span>本机设备</span>
        </div>
        {device && (
          <p className="field-note">
            设备 ID：<code style={{ wordBreak: "break-all" }}>{device.id}</code>（版本{" "}
            {device.version}）
          </p>
        )}
        <div className="btn-row">
          <TextField value={deviceName} onChange={setDeviceName} placeholder="设备名" />
          <Button variant="secondary" className="capture-btn" onClick={() => void rename()}>
            保存设备名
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
}: {
  app: AppStateApi;
  settings: AppSettings;
  apply: (p: Partial<AppSettings>) => void;
  applyDebounced: (p: Partial<AppSettings>) => void;
}) {
  const [picking, setPicking] = useState(false);
  const pick = async () => {
    setPicking(true);
    try {
      const path = await open({
        title: "选择背景图片",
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
      app.pushToast({ kind: "error", text: `选择图片失败：${e instanceof Error ? e.message : e}` });
    } finally {
      setPicking(false);
    }
  };
  return (
    <div className="background-section">
      <div className="background-head">
        <span>自定义背景图片</span>
        <span className="background-actions">
          <Button variant="secondary" className="capture-btn" disabled={picking} onClick={() => void pick()}>
            选择图片
          </Button>
          <Button
            variant="secondary"
            className="capture-btn"
            disabled={!settings.bg_image}
            onClick={() => void app.clearBackgroundImage()}
          >
            移除
          </Button>
        </span>
      </div>
      <div className="background-controls">
        <label className="range-row">
          <span>不透明度 {Math.round(settings.bg_opacity * 100)}%</span>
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
          <span>模糊 {settings.bg_blur}px</span>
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
          <span>亮度 {Math.round(settings.bg_brightness * 100)}%</span>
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
          <span>适配方式</span>
          <Select
            value={settings.bg_fit}
            onChange={(v) => apply({ bg_fit: v as AppSettings["bg_fit"] })}
            options={[
              { value: "cover", label: "Cover（铺满裁剪）" },
              { value: "contain", label: "Contain（完整显示）" },
              { value: "fill", label: "Fill（拉伸）" },
            ]}
          />
        </label>
      </div>
      <p className="field-note">仅本地保存（图片复制到数据目录），不上传。超过 8MB 会拒绝。</p>
    </div>
  );
}
