# Changelog / 更新日志

All notable changes to this project will be documented in this file.
本项目的所有重要变更均记录在此文件中。

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [0.5.2] - 2026-12-26

### 简体中文

- **稳定性与可选依赖热卸载加固**：校验 ConVar 访问索引边界、按收件人语言本地化默认踢人原因、收敛群组禁言核对逻辑；为可选 `imomoe_chat_prefix` 导入补齐 `plugify::is_loaded` 热卸载门控，为 `menu.rs` FFI 回调补齐 `catch_unwind` 边界保护，并统一 Rust `1.101.0` 工具链。

### English

- **Stability & Optional Companion Guard Hardening**: Validated ConVar access indices, localized default kick reasons for recipients, consolidated group-mute reconciliation, gated optional `imomoe_chat_prefix` calls with `plugify::is_loaded`, wrapped `menu.rs` FFI callbacks in `catch_unwind`, and pinned Rust `1.101.0`.

## [0.5.1] - 2026-12-07

### 简体中文

- 按需探测 NativeBase `0.7.2` 的 `SetCustomHudMenuTimeout` 与 `HasHudCapture`（最低运行依赖仍保持 `>=0.7.0`）：在 `0.7.2+` 上由 NativeBase 驱动 20 秒超时倒计时与交互续期；当非菜单捕获 HUD 占住鼠标时提示 `menu_busy` 而非误报 `menu_unavailable`，并允许与其他 S2SDK 菜单双向对称替换。
- 默认打包依赖配对更新至 NativeBase `0.7.2`，并在默认 UI Addon 中加入独立 `#Back` 底部按钮与 `.info-view` 样式支持。

### English

- Probed NativeBase `0.7.2` `SetCustomHudMenuTimeout` and `HasHudCapture` when present (preserving `>=0.7.0` compatibility): delegates 20s idle countdown and click renewal to NativeBase, replies with `menu_busy` when a non-menu capture HUD holds input instead of `menu_unavailable`, and allows symmetric replacement of other S2SDK menus.
- Updated default package pairing to NativeBase `0.7.2` and added the dedicated `#Back` footer button and `.info-view` styling in the default UI addon.

---

## [0.5.0]

### 简体中文

- 新增通用 `!admin` 外部管理分类扩展接口（`RegisterAdminMenuEntry`、`UnregisterAdminMenuEntry`、`OpenAdminMenu` 及回调原型），供伴随插件按权限向 `!admin` 根目录注入子入口并在状态锁外打开子菜单。
- 所有 `!admin` 菜单页由插件侧驱动 20 秒超时，并按需探测 NativeBase `0.7.1` 的 `SetCustomHudMenuSubtitle` 实现 1 Hz 实时倒计时（最低依赖仍保持 NativeBase `>=0.7.0`）。

### English

- Added generic external `!admin` category registration exports (`RegisterAdminMenuEntry`, `UnregisterAdminMenuEntry`, `OpenAdminMenu` and callback prototypes) so companion plugins can mount permission-gated root entries and open their menus outside Admin's state lock.
- Switched `!admin` menu timeouts (20s) to plugin-side tracking with a 1 Hz countdown suffix via NativeBase `0.7.1` `SetCustomHudMenuSubtitle` (retaining `imomoe_native_base >=0.7.0` compatibility).

---

## [0.4.0]

### 简体中文

- Admin 最低要求 NativeBase 0.7.0；打包时统一校验命令与 HUD 接口。
- `!admin` 直接打开自定义 HUD，死亡后仍可使用。移除数字菜单、`!admin hud`、`!admin chat` 和 `menu.backend`。菜单不可用时提示安装所需 UI 资源，直接管理指令仍可使用。
- 「选择后关闭」移到各级菜单的底部复选框。切换时原位刷新，保留页码与光标；偏好跟随本次 Steam 连接。

### English

- Admin requires NativeBase 0.7.0 or later. Packaging verifies command and HUD imports together.
- `!admin` opens the custom HUD directly, even while dead. The digit menu, `!admin hud`, `!admin chat`, and `menu.backend` are removed. If the HUD is unavailable, chat explains the requirements and direct admin commands remain available.
- Every menu level has a **Close after action** footer checkbox. It updates in place without moving the cursor or changing pages. The preference follows the current Steam connection.

---

## [0.3.0]

### 简体中文

- `!admin` 按玩家管理、通信管理、服务器与对局分组；只显示有权限的动作，返回键每次退回一级。
- 冻结、穿墙、禁麦、禁言、双禁显示目标当前状态，并在同一行切换。服务器动作无需选人。
- 根菜单可切换本次连接的「选择后关闭」。连续操作时，数字菜单保留当前页；NativeBase 0.6.1 鼠标菜单原位刷新，离线目标保留原行并禁用。

### English

- `!admin` groups permitted actions under Player Commands, Comms Commands, and Server & Match. Back returns one level; server actions run directly.
- Freeze, noclip, mute, gag, and silence show each target’s current state and toggle from the same row.
- Choose Close after action on the root menu to change the setting for this connection. Stay-open mode keeps the current page, refreshes the NativeBase 0.6.1 mouse menu in place, and disables departed targets without moving rows.

---

## [0.2.0]

### 简体中文

- `!admin` 支持 NativeBase 鼠标菜单。挂载 UI Addon 后用 `!admin hud` 启用；未确认或后端不可用时仍使用数字。
- 导出 `ApplyGag`，供伴随插件按现有禁言权限、免疫和持久化规则处理文字聊天处罚。

### English

- `!admin` supports the NativeBase mouse menu. Use `!admin hud` after mounting the UI addon. Digits remain available without it.
- Companion plugins can apply text-chat gags with `ApplyGag`, using the existing permission, immunity and persistence rules.

---

## [0.1.1] - 2026-12-01

### 简体中文

- 复活命令现在确认“已请求复活”，不再提前报告玩家已复活。Admin 收到的控制台和聊天命令名不再区分大小写。
- 批量处理禁言查询；命令只读取所需的玩家名单，全服公告也不再为每位接收者重复获取前缀。
- 运行依赖改为最低版本：S2SDK ≥ 3.5.2、NativeBase ≥ 0.4.0，并明确要求权限连接器 ≥ 1.0.1。打包时验证所选依赖是否提供 Admin 实际调用的接口。

### English

- Respawn now acknowledges the request instead of reporting that the player is already alive. Admin handles the console and chat command names it receives case-insensitively.
- Mute checks are batched, commands only read the roster they need, and announcements resolve their chat prefix once per broadcast.
- Compatible S2SDK (≥ 3.5.2) and NativeBase (≥ 0.4.0) releases are accepted at runtime; the permissions connector must be ≥ 1.0.1. Packaging checks the selected providers against the interfaces Admin calls.

---

## [0.1.0] - 2026-11-22

### 简体中文

- **管理命令与目标解析**：实现 35 条控制台与聊天管理命令，复用 `permissions` 权限与免疫体系，支持 SteamID64、slot/userid、唯一昵称与集合目标解析，覆盖踢出、在线/离线封禁、通信处罚、救场与对局控制。
- **执勤与社区工具**：支持管理内聊（`!a` / `say_team @`）、带防刷冷却的举报（`!report` / `say @`）及落盘日志、匿名执勤（`!hide`）、规则、帮助与定时公告（可选联动 `imomoe_chat_prefix`）。
- **配置热重载与持久化**：提供带 JSON Schema 校验的 JSONC 热重载（`imomoe_reload` / `!iareload`）、双语文案（`zh-CN` / `en`）、ConVar 白名单，以及 SQLite 历史记录与原子替换 JSON 文件降级存储。
- **Plugify 跨插件 ABI**：在 [imomoe_admin.pplugin](imomoe_admin.pplugin) 导出 9 个方法，供伴随插件查询状态、判定免疫、执行处罚、通知在线管理及协调 `noclip` 所有权。

### English

- **Moderation Commands & Target Resolver**: Added 35 console and chat moderation commands reusing `permissions` rights and immunity, supporting SteamID64, slot/userid, unique substring names, and group selectors for kicks, online/offline bans, comms restrictions, rescue actions, and match control.
- **Admin Duty & Community Tools**: Added private admin chat (`!a` / `say_team @`), cooldown-protected reports (`!report` / `say @`) with `data/reports.log` persistence, anonymous duty (`!hide`), rules, help, and scheduled announcements (with optional `imomoe_chat_prefix` integration).
- **Schema-Validated Reload & Storage**: Added atomic JSONC configuration hot-reload (`imomoe_reload` / `!iareload`), bilingual translations (`zh-CN` / `en`), ConVar allowlisting, SQLite history storage, and atomic JSON file fallback.
- **Plugify Cross-Plugin ABI**: Exported 9 methods in [imomoe_admin.pplugin](imomoe_admin.pplugin) for companion plugins to query state, check immunity, enforce bans/mutes, notify admins, and coordinate `noclip` ownership.
