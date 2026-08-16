# TokenPulse

[English](README.en.md) | 中文


Windows 桌面端的 AI 用量统计工具。通过本地代理或转录解析捕获 AI API 请求，统计 Token 与成本，展示 Provider 余额、会话与项目维度数据。

## 功能

### 用量与成本
- Token 统计（Input / Output / Cache / Reasoning），按今日、本周、本月、累计汇总
- 成本计算：价格表可配置；未知价格显示 N/A，不折算为 0
- 多维度统计：模型、Provider、账号、会话、项目、日期
- 历史趋势、缓存命中率、模型排行

### 余额与预算
- DeepSeek 官方余额，多币种显示与自动汇率
- 月度 / 周度预算、月底预测、异常提醒
- 订阅记录：续费日、当月用量成本对比、回本倍数

### 捕获
- 本地代理（仅监听 127.0.0.1，支持流式）
- 转录解析：Codex、Claude Code、OpenCode、Cursor、Gemini CLI
- 通用 OpenAI-compatible 自定义 Provider
- 跨来源去重，避免重复计数

### 会话与项目
- 会话聚合：标题、请求数、Tokens、成本
- 项目归因：按 Git 仓库 / 工作目录自动识别

### 界面
- 无边框圆角窗口；Compact / Normal / Expanded 三档尺寸
- 不透明度（60–100%）、置顶、失焦变暗
- 托盘与全局快捷键 Ctrl+Shift+D；单实例
- 14 套主题 + 自定义主题 + 自定义背景

### 多语言
中文、English、日本語、한국어、Español、Français、Deutsch、Português、Русский、Italiano

### 数据管理
- 本地 SQLite；CSV / JSON 导出（含增量）、自动导出
- 自动备份（每日，保留 7 份）、备份 / 恢复
- 可选 HTTP API 与多设备同步
- 更新检查（GitHub Releases）

### 诊断
数据库健康、Cost N/A 原因、WSL 状态、捕获工具状态

## 系统要求

- Windows 10/11 x64
- WebView2 Runtime（Windows 10/11 通常已预装）

## 安装

从 [Releases](https://github.com/Shirokkawa/TokenPulse/releases) 下载安装包或便携版 exe 直接运行。

## 快速开始

1. 设置 → API：填入 DeepSeek API Key（写入 Windows 凭据管理器）。
2. 设置 → 用量追踪：开启本地代理或启用转录捕获。
3. 将 AI 工具的 Base URL 指向 `http://127.0.0.1:<端口>/v1`。
4. 主页查看 Token、成本、余额；用量、模型、会话、诊断页查看明细。

## 数据与隐私

- 仅保存元数据（token、模型、时间、会话、项目）；不保存 prompt、回复、源码。
- API Key 存于 Windows 凭据管理器，不写入数据库，不上传。
- 数据位于本机 `%APPDATA%\DeepSeekMonitor\data.db`。
- HTTP API 与多设备同步默认关闭，需手动开启。

## 从源码构建

环境：Windows、MSVC Build Tools、Rust、Node.js 18+。

```powershell
npm install
node node_modules/typescript/bin/tsc --noEmit
node node_modules/vite/bin/vite.js build
cargo test
cargo build --release
```

## 目录结构

- `src/`：React 前端
- `src-tauri/`：Rust / Tauri 后端
- `src-tauri/src/capture/`：转录解析与自动捕获

## 许可

MIT
