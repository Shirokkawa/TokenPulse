# TokenPulse

Windows 桌面端的 AI 用量统计工具。通过本地代理或转录解析捕获 AI API 请求，统计 Token 与成本，展示 Provider 余额、会话与项目维度数据。

## 功能

- Token 统计：Input / Output / Cache / Reasoning，按今日、本周、本月、累计汇总
- 成本：价格表可配置；未知价格显示 N/A，不折算为 0
- 余额：DeepSeek 官方余额接口，与本地用量分开显示
- 捕获：本地代理（仅监听 127.0.0.1），以及 Codex / Claude Code / OpenCode / Cursor / Gemini CLI 转录解析
- 会话与项目：按会话标识与工作目录归并，展示标题、Tokens、成本
- 多 Provider：内置 DeepSeek；可添加 OpenAI-compatible 自定义 Provider（测试连接、拉取模型、定价）
- 多语言：中文、English、日本語、한국어、Español、Français、Deutsch、Português、Русский、Italiano
- 窗口：无边框圆角、三档尺寸、不透明度、托盘、全局快捷键、单实例
- 数据：本地 SQLite，支持导出、备份、恢复；可选 HTTP API 与多设备同步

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