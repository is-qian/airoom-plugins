# CLI 切换器（`cli-switch`）

遵循 airoom Process API 1 与 Panel API 2 的通用扩展插件，用于统一管理并安全切换 **Claude Code**、**Codex CLI** 与 **Antigravity CLI（`agy`）** 的供应商与官方账号配置。

## 核心能力

- **统一档案管理**：按 CLI 能力支持 `api_relay`（Claude Code、Codex CLI）与 `oauth_snapshot`（三端）档案，支持新建、捕获当前实时配置、编辑（修改非密钥字段保留原密钥）、复制、删除与一键切换。
- **无损原生配置更新**：
  - Claude Code（`~/.claude/settings.json` 与 `~/.claude/.credentials.json`）：仅更新 `env.ANTHROPIC_*` 与模型配置，保留 `hooks`、`plugins`、`statusLine` 等无关字段。
  - Codex CLI（`~/.codex/config.toml` 与 `~/.codex/auth.json`）：基于 `toml_edit` 保注释无损更新 `model_provider` 与 `[model_providers.<id>]`，完整保留注释及 `[projects.*]`、`[hooks]`、`[tui]` 等配置段。
  - agy（`~/.gemini/antigravity-cli/antigravity-oauth-token` 与 `settings.json`）：专注多账号 OAuth 快照切换与默认模型/档位无损合并。
- **防丢号与安全切换**：
  - 身份确认一致时执行 OAuth 切走前回写（Sync-Back），防止 refresh token 轮转丢失；身份不一致或未入库凭据在覆盖前自动完整备份。
  - 每次切换与恢复前自动创建可回滚快照（按 CLI 独立保留最近 20 份），支持一键回滚与恢复后再回滚。
  - 写入前校验原生 JSON/TOML 语法（损坏文件逐字节不变）、采用同目录临时文件 + `0600` + `fsync` + 原子 rename 落盘，并在切换 agy 前检测 `agy server status`，存在活跃回合时默认拒绝切换。
- **冲突检测与体检**：检测环境变量与局部配置文件覆写冲突；支持并发短超时 HTTP 端点测速（默认无认证）；支持 `agy` 登录态与配额体检。

## 本机安全边界说明

插件档案与备份快照仅保存在宿主机 `~/.airoom/plugin-data/cli-switch/`（目录权限 `0700`、文件权限 `0600`）。该权限可隔离同机其他系统用户访问，但无法防止同一系统账户下的其他本机进程读取本地文件。所有接口响应、错误信息与面板事件均不输出明文 API Key 或 OAuth Token。
