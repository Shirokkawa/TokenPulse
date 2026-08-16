# TokenPulse 使用说明书

> Windows 桌面悬浮小组件 —— AI Usage Intelligence Center。
> 本地统计 AI Coding / Agent 工具的 Token 用量与成本，监控 DeepSeek 等 Provider 的余额，并支持多语言界面。

核心问题一句话：**还有多少钱、今天用了多少 Token、这个月花了多少钱、这些 Token 是哪个会话/项目用的。**

---

## 1. 快速开始

1. **启动**：双击 `TokenPulse.exe`。首次启动会先显示引导提示。
2. **配置 DeepSeek API Key**：进入「设置 → API」，粘贴你的 DeepSeek API Key。
   - Key 只保存在 **Windows 凭据管理器** 中，绝不写入数据库、日志或前端。
3. **开始记录用量**（任选其一，可同时）：
   - **本地代理（Proxy）**：在「设置 → 用量追踪 → 本地代理」开启 Proxy，然后把 AI 工具的
     API Base URL 指向 `http://127.0.0.1:<端口>/v1`。每次请求的 `usage` 都会被自动记录。
   - **转录捕获（Transcript）**：开启「自动捕获」后，TokenPulse 会读取本机 Codex / Claude Code /
     OpenCode / Cursor / Gemini CLI 的本地转录文件，自动提取 Token / 模型 / 会话等元数据。
4. **查看数据**：主页（总览）看今日 / 本月 / 费用 / 余额；「用量」「模型」「会话」「诊断」页看细节。

> 提示：代理目前只转发 **DeepSeek**；自定义 OpenAI-Compatible Provider 通过转录捕获 + 价格表来计算成本。

---

## 2. 核心概念（重要）

### 2.1 余额 vs 本地用量

- **余额（Balance）**：来自 DeepSeek **官方余额 API**（`GET /user/balance`），是账户真实余额。
- **本地用量（Local Usage）**：来自 TokenPulse 本地代理 / 转录捕获，是**你机器上捕获到的请求**。

两者严格区分。TokenPulse **不会**从 DeepSeek 官方查询“账户级 Token 用量”——官方不提供该接口，
我们绝不伪造。UI 中「Usage source: Local Proxy」等提示就是告诉你数据来自哪里。

### 2.2 Cost 的四种状态

| 状态 | 含义 | UI 显示 |
|---|---|---|
| Official | 官方价格，精确 | 金额（如 ¥1.23） |
| Calculated | 你配置的价格计算 | 金额（Estimated） |
| Estimated | 估算 | 金额（Estimated） |
| Unavailable | 该模型没有可用价格 | **N/A（Pricing unavailable）** |

**未知价格永远是 N/A，绝不显示 ¥0.00。** 聚合统计中，部分请求无价格时会显示
“已知金额 + N 个未计价请求”；全部无价格时显示 N/A。

### 2.3 为什么 Cost 是 N/A（最常见原因）

1. **模型没有价格**：到「设置 → 价格」给该模型添加价格，并把来源选为 **Custom**（示例价不计成本）。
2. **模型名未知**：转录中没有模型名（例如 Codex 旧记录）。到「设置 → 用量追踪 → 重新解析历史数据」
   重新解析，或检查工具配置是否正确。
3. **Provider 未识别**：无法匹配到已知 Provider 时不会计价。可在「设置 → Providers」注册自定义 Provider。

---

## 3. 功能一览

### 3.1 统计与数据
- 今日 / 本周 / 本月 / 累计 Token（Input / Output / Cache / Reasoning）
- 今日 / 本月 / 累计 Cost（遵循上面的四态规则，绝不 ¥0 冒充）
- 按 Provider / 账号 / 模型 / 会话 / 项目 / 日期多维度统计
- 趋势图（1h / 6h / 24h / 7d / 30d / 1y）、缓存命中率、模型排行
- 会话（Session）聚合：知道每个会话用了多少 Token、花了多少钱；有对话标题时显示人类可读名称
- 项目归因：按工作目录 / Git 仓库自动归因到项目（带可信度等级）
- 预算：月度 / 周度预算 + 进度条 + 异常提醒
- 多币种显示：USD / CNY / JPY / EUR 等，可自动拉取汇率；无可靠汇率时不虚构换算

### 3.2 捕获
- **本地代理**：只监听 127.0.0.1，支持流式请求，自动注入 `include_usage`
- **转录捕获**：Codex / Claude Code / OpenCode / Cursor / Gemini CLI / Generic OpenAI
- 增量监听（3 秒轮询）、后台数据库扫描、周期兜底
- 跨来源防重复：代理与转录不会重复计数（源头互斥，无法确认时保留两条，绝不丢数据）

### 3.3 窗口与体验
- 无边框圆角窗口、可拖动、置顶、失焦自动变暗（90% / 5% 规则，60% 封底）
- 三档尺寸：Compact / Normal / Expanded
- 不透明度滑块（60%–100%，每 5% 一档，默认 95%）
- 14 套主题 + 自定义主题 + 自定义背景图
- 单实例：重复启动只会唤起已打开的窗口；新版本启动会自动替换旧实例且配置不丢
- 不在任务栏显示（托盘图标在「隐藏的图标」里），全局快捷键 Ctrl+Shift+D 显示/隐藏

### 3.4 订阅对比（记录 AI 订阅费用）
「设置 → 订阅」：手动记录每个 AI 账号的**订阅价格与续费日**，TokenPulse 会对比**当月实际用量成本**，
给出**回本倍数**（用量成本 ÷ 订阅价格），帮你看清订阅到底值不值。

### 3.5 数据管理
- 导出：Usage / Sessions / Models / Costs / Projects / Subscriptions / Providers / Accounts，
  CSV 或 JSON；支持增量导出
- 自动备份（每日，保留 7 份）、备份 / 恢复
- HTTP API（可选密钥）：`/api/health`、`/api/stats`、`/api/snapshot`、`/api/stats/stream`
- 多设备 Hub 同步（可选）：按 request_id 去重，定时自动同步
- 更新检查：配置 GitHub 仓库后自动检测新版本

### 3.6 多语言
「设置 → 外观 → 语言」：支持 中文 / English / 日本語 / 한국어 / Español / Français /
Deutsch / Português / Русский / Italiano，默认中文。切换后主要界面即时生效；
英文专有名词（Tokens / Provider / API 等）在所有语言中保持英文。

---

## 4. 隐私

- 只保存**元数据**：Token / 模型 / 时间 / 会话标识 / 项目。**绝不保存** prompt、assistant 回复、源码。
- API Key / OAuth / 登录凭据只进 Windows 凭据管理器，不上传、不落库、不写日志（日志已做 redact）。
- 默认不上传任何数据；HTTP API 与 Hub 同步均为**可选手动开启**。
- 不安装驱动、不安装 CA、不做 HTTPS 中间人。
- 一切数据都在本机 SQLite（`%APPDATA%\DeepSeekMonitor\data.db`）。

---

## 5. 常见问题（FAQ）

**Q：主页显示 0 Token，但我明明用了 AI？**
检查：代理是否开启？工具是否真的把 Base URL 指向了 TokenPulse？转录捕获是否开启？
「设置 → 用量追踪」会显示 Proxy 状态与最近捕获时间。

**Q：为什么某个会话显示 Uncategorized？**
该会话的请求没有可识别的会话标识，因此归为一类；仍计入今日 / 本月 / 模型统计。

**Q：Cost 显示 N/A？**
见 2.3 节。通常是模型没有 Custom 价格。

**Q：怎么让自定义 OpenAI-Compatible Provider 生效？**
「设置 → Providers」添加 Provider → 配置 Key（存凭据管理器）→ 测试连接 → 拉取模型 →
在「价格」里为模型定价（选 Custom 并填写价格）。转录捕获会把匹配的记录归因到该 Provider。

**Q：删除自定义 Provider 会丢数据吗？**
不会。会清除它的凭据，但历史记录与价格表保留，成本不会因此变成 N/A。

---

## 6. 技术栈与开发

- Tauri 2.x + Rust（Windows）
- React 19 + TypeScript + Vite
- Recharts（图表）、SQLite / rusqlite、Windows Credential Manager（keyring）
- 官方插件：window-state / autostart / global-shortcut / notification / dialog

开发命令（Windows + MSVC）：

```powershell
# 前端检查
node node_modules/typescript/bin/tsc --noEmit
node node_modules/vitest/vitest.mjs run
node node_modules/vite/bin/vite.js build

# Rust 检查与测试
cargo check
cargo test

# 打包（生成 exe + NSIS + MSI）
node node_modules/@tauri-apps/cli/tauri.js build
```

---

## 7. 版本

- 当前版本：8.10.0
- 数据库：SQLite，版本化迁移（v1 → v6），历史数据自动升级，不丢失。
