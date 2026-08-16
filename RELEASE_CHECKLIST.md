# TokenPulse 发布前回归清单（1.0）

## 构建/安装
- [ ] `cargo test`（当前 110 通过）、`cargo check`、`tsc`、`vitest`、`vite build` 全绿
- [ ] `tauri build` 生成 exe / NSIS / MSI，产物命名含版本号
- [ ] 全新安装 → 启动 → 关闭 → 卸载，无残留进程/文件
- [ ] 覆盖安装（旧版 → 新版）后配置保留、数据不丢
- [ ] 便携版双击即用，不写注册表

## 启动/窗口
- [ ] 冷启动 5 次：无白块、无外围框、无任务栏出现、无崩溃
- [ ] 单实例：再启动一份只唤起现有实例；新版本能替换旧版本
- [ ] 圆角/无边框正常；三尺寸（Compact/Normal/Expanded）无溢出
- [ ] 置顶、失焦变暗（90%/5% 规则）、不透明度滑块即时生效
- [ ] 托盘：图标在“隐藏的图标”可找到；Show/Hide/Refresh/Settings/Exit 正常；点击不回流任务栏

## 数据
- [ ] 代理/转录/Watcher 捕获后，Today/Month/模型/会话正确更新
- [ ] 未知价格显示 N/A（绝不 ¥0）；部分无价格时显示未计价数量
- [ ] 余额（DeepSeek）显示且与 Local Usage 明确区分
- [ ] 备份/恢复、自动备份（每日，保留 7 份）正常
- [ ] 导出各实体（Usage/Sessions/Models/Costs/Projects/Subscriptions/Providers/Accounts）正常
- [ ] 自定义 Provider：添加 → 配置 Key（仅凭据管理器）→ 测试连接 → 拉取模型 → Pricing 定价 → 转录归因到该 Provider
- [ ] 删除自定义 Provider 后凭据被清除、历史 pricing/记录保留（成本不丢失）

## 网络/同步
- [ ] HTTP API：/api/health、/api/stats、/api/snapshot、/api/devices、/api/stats/stream 鉴权正确
- [ ] Hub 推送/拉取、定时自动同步去重正确
- [ ] 更新检查：配置仓库后能发现新版本并给出下载链接

## 隐私
- [ ] 不上传正文/源码/凭据；API Key 只在凭据管理器
- [ ] 日志不出现 API Key（已 redact）

## 发布件
- [ ] 代码签名（SmartScreen 提示消失）
- [ ] README / LICENSE / 更新说明齐全
- [ ] GitHub Release：tag 与 APP_VERSION 一致（升级判断依赖数字版本单调递增）
