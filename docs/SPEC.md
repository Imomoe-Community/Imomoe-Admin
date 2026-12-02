# Imomoe-Admin 需求与架构规格说明书 / Specification

[简体中文](#简体中文) | [English](#english)

---

## 简体中文

> **文档状态**：一期需求基线；构建与接入入口见 [README](../README.md)。  
> **仓库与插件**：`Imomoe-Admin`（Plugify 插件名 `imomoe_admin`，见 [`imomoe_admin.pplugin`](../imomoe_admin.pplugin)）。  
> **定位**：完全独立运行的 CS2 通用服务器管理与基础便民插件，不强依赖 `FunRounds`；未来由 `FunRounds`、`Imomoe-MapManager` 与 `Imomoe-VoteManager` 可选接入本插件及 `plugify-plugin-permissions`。

---

### 一、生态定位与插件族命名

整个 Imomoe CS2 管理与社区套件按 SourceMod「小而专」思路拆分为松耦合的独立 Plugify 插件：

```mermaid
flowchart TD
    Perms["plugify-plugin-permissions + permissions-connector-s2<br/>（已安装底座：用户/组/继承/过期/原生 Immunity）"]
    S2SDK["s2sdk v3.5.2<br/>（引擎接口：Kick / 禁麦 / ServerCmd）"]
    NativeBase["Imomoe-NativeBase-CS2 0.7.0+<br/>（引擎 userid / 强制复活 / HUD）"]
    Fixes["Imomoe-ServerFixes-CS2<br/>（聊天准入 / 语音修复 / noclip 恢复 / 换队限流）"]
    Prefix["imomoe_chat_prefix（可选）<br/>（统一聊天前缀）"]

    Admin["Imomoe-Admin（本期设计对象）<br/>目标解析 / 执法处罚 / 救场指令 / OP 执勤 / 基础便民 / Admin API"]
    MapMgr["Imomoe-MapManager（远期独立插件）<br/>!map / !nextmap / !rtv / !nominate / 局末投票 / 工坊图池"]
    VoteMgr["Imomoe-VoteManager（远期独立插件）<br/>通用互斥投票会话 API + !votekick / !votemute / !vote"]
    FunRounds["FunRounds（独立玩法，未来兼容接入）"]

    Admin --> Perms
    Admin --> S2SDK
    Admin --> NativeBase
    Admin -.可选前缀.-> Prefix
    Admin -.单所有权协同.-> Fixes

    VoteMgr -.权限/免疫/处罚执行.-> Admin
    MapMgr -.权限校验.-> Admin
    MapMgr -.复用投票会话.-> VoteMgr
    MapMgr --> S2SDK
    FunRounds -.可选权限.-> Perms
```

#### 远期规划插件分工
- **`Imomoe-MapManager`**：全权负责地图管理，包括管理员手动换图（`imomoe_map` / `!map`、`imomoe_nextmap` / `!nextmap`）、标准图与工坊图池（`changelevel` / `ds_workshop_changelevel` / `host_workshop_map`）、`!rtv` / `!nominate` / 局末投票与地图冷却。**本期 `Imomoe-Admin` 不包含任何换图命令。**
- **`Imomoe-VoteManager`**：全权负责通用投票会话引擎（全服互斥投票队列、防刷冷却、比例裁决、对外投票 API），并内置玩家投票踢出/静音（`!votekick`、`!votemute`）及 OP 自定义投票（`!vote`），通过 `Imomoe-Admin` 校验权限/免疫并执行处罚结果。**本期仅作架构留白，暂不实现。**

---

### 二、一期核心设计：`Imomoe-Admin`

#### 2.1 权限与免疫体系（基于最新版 `plugify-plugin-permissions`）

1. **直接复用 `plugify-plugin-permissions` + `permissions-connector-s2`**：
   - 最新版 `plugify-plugin-permissions` 已原生提供：
     - 用户、分组、父组继承与优先级（Priority）；
     - 节点通配符（如 `imomoe.admin.*`）与权限过期时间；
     - **原生免疫值（Immunity）**：支持为玩家或组配置免疫度（`-1` 继承最高组优先级），执行者免疫度须 `>=` 目标免疫度；
     - `permissions-storage`（默认本地 SQLite `permissions.db`）与 `perms_*` 维护命令。
   - **本插件职责**：`imomoe_admin.pplugin` 声明 `permissions` 依赖，用户与组仍由权限插件管理。Rust 绑定随源码编译；更新所用接口时，在构建前用[生成脚本](../scripts/generate-bindings.ps1)读取目标插件清单。启动和热加载不会重新生成绑定。
   - **权限组件**：Linux 直接使用 `permissions-connector-s2 >=1.0.1` 和 `permissions-storage >=1.0.3` 的官方包，无需源码补丁；storage 保留离线用户既有昵称与 `lastvisit_at`。Windows 同载时，若 DLL 未包含 [Go TLS 修复 `35b807d`](https://github.com/golang/go/commit/35b807d)，用包含该修复的 Go 无补丁重编两份 DLL，避免争用 `ArbitraryUserPointer`。
2. **仅在本插件内补充管理侧策略**：
   - 目标自指开关（如是否允许对自己使用 `!slap`/`!respawn`/`!noclip`）；
   - RCON / 服务端控制台始终拥有最高权限与最高免疫，不受玩家免疫限制；
   - 权限节点命名空间统一使用 **`imomoe.admin.<action>`**（如 `imomoe.admin.ban`、`imomoe.admin.kick`、`imomoe.admin.cvar`、`imomoe.admin.teleport`）。

#### 2.2 目标选择器（Target Resolver）

统一在纯 Rust Core 中实现，所有带 `<目标>` 参数的指令共享同一套解析与安全过滤：
- **单目标匹配**：
  - 17 位 SteamID64（`7656119...`，离线指令如 `imomoe_addban` / `imomoe_unban` 强制要求）；
  - `#userid:N` 或 `#slot:N`；简写 `#N` 同时命中两名玩家时，拒绝执行并列出候选；
  - 昵称子串模糊匹配（不区分大小写；若命中 ≥2 名在线玩家，**拒绝执行**并列出匹配候选，防止误执法）。
- **集合选择器**（按命令标记 `allow_multi_target` 控制开放范围，高危指令如 `imomoe_ban` 默认禁用群选）：
  - `@me`（自己）、`!@me`（除自己外所有人）、`@all`、`@t`、`@ct`、`@spec`、`@alive`、`@dead`、`@bots`、`@humans`。
- **免疫拦截**：集合展开或单目标匹配后自动比对免疫度，跳过/拒绝高免疫目标并向执行者输出清晰反馈。

#### 2.3 配置与持久化存储

1. **JSONC 配置 + JSON Schema**：
   - 沿用 `Imomoe-Server-Sounds` 规范，使用 `jsonc-parser` + `serde_json`，配置置于 `configs/imomoe_admin/` 并附带 `schemas/`：
     - `admin.jsonc`：存储驱动选择、默认惩罚时长、隐身执勤设置、ConVar 白名单、举报冷却与日志开关；
     - `announcements.jsonc`：定时滚动公告条目、发送周期、`!rules` / `!help` 文本配置；
     - `translations/*.jsonc`：按 `GetClientLanguageCode` 渲染的双语（`zh-CN` / `en`）文案。
   - 校验配置结构、必需词条及非空文本；支持注释和尾随逗号。运行时另检查相对 SQLite 路径是否符合宿主路径规则、默认时长是否可用秒数表示。
2. **可选 SQLite + 本地 JSON 文件降级（未来可扩展 MySQL）**：
   - Core 抽象 `PunishmentStore` trait，Adapter 提供两种内置驱动：
     - **SQLite（推荐）**：`"storage": { "driver": "sqlite", "path": "data/imomoe_admin.db" }`，记录有效与历史 Ban/Mute/Gag 与基础审计索引；
     - **本地文件降级（未启用 SQLite 时）**：`"driver": "file"`，将仍在有效期内的封禁与通信处罚分别持久化到 `data/bans.json` 与 `data/comms.json`，采用**同目录临时文件 + 原子替换**，保证关闭 SQLite 时重开服务器依然生效。
   - **远期 MySQL**：后续多服共享封禁时只需新增异步 MySQL `PunishmentStore` 实现，不改动业务命令层。

#### 2.4 一期命令矩阵（控制台统一 `imomoe_` 前缀）

> **命名约定**：控制台命令统一 `imomoe_<action>`（如 `imomoe_ban`）；聊天触发统一支持 `!` / `/` 短指令（如 `!ban`、`!kick`）。时长参数统一支持 `0`（永久）、`10m`、`2h`、`7d`、`1w`。

| 分类 | 控制台命令 | 聊天快捷指令 | 功能与边界说明 | 默认权限节点 |
| :--- | :--- | :--- | :--- | :--- |
| **踢出与封禁** | `imomoe_kick`<br>`imomoe_ban`<br>`imomoe_addban`<br>`imomoe_unban`<br>`imomoe_banlist` | `!kick`<br>`!ban`<br>`!addban`<br>`!unban`<br>`!banlist` | 按原生原因码踢出；在 Steam 身份验证回调检查有效封禁并断开。自定义原因供服务端诊断，封禁原因与到期时间可由管理命令查询；客户端沿用 CS2 原生提示。支持离线 SteamID64 补封、解封与分页查询。 | `imomoe.admin.kick`<br>`imomoe.admin.ban`<br>`imomoe.admin.unban` |
| **通信管控** | `imomoe_mute` / `imomoe_unmute`<br>`imomoe_gag` / `imomoe_ungag`<br>`imomoe_silence` / `imomoe_unsilence`<br>`imomoe_comms` | `!mute` / `!unmute`<br>`!gag` / `!ungag`<br>`!silence` / `!unsilence`<br>`!comms` | `mute` 禁麦（语音监听屏蔽）、`gag` 禁言（文字聊天拦截）、`silence` 同时禁用；支持限时与持久化；`!comms` 允许玩家自查当前限制与剩余时间。 | `imomoe.admin.mute`<br>`imomoe.admin.gag` |
| **玩家救场与调队** | `imomoe_slay`<br>`imomoe_slap`<br>`imomoe_team`<br>`imomoe_swap`<br>`imomoe_respawn`<br>`imomoe_tp` / `imomoe_bring` / `imomoe_goto`<br>`imomoe_freeze` / `imomoe_unfreeze`<br>`imomoe_noclip` | `!slay`<br>`!slap`<br>`!team`<br>`!swap`<br>`!respawn`<br>`!tp` / `!bring` / `!goto`<br>`!freeze` / `!unfreeze`<br>`!noclip` | 处死、轻拍（可选伤害）、强行切队/换边、强制复活、传送拉人/前往、冻结与飞行；`freeze`/`noclip` 绑定玩家当前生命与连接，在死亡/换图/断线/卸载时自动回收插件持有的状态。 | `imomoe.admin.slay`<br>`imomoe.admin.team`<br>`imomoe.admin.respawn`<br>`imomoe.admin.teleport`<br>`imomoe.admin.cheat` |
| **OP 执勤工具** | `imomoe_who`<br>`imomoe_hide`<br>`imomoe_adminchat` | `!who`<br>`!hide`<br>`!a <消息>` 或 `say_team @<消息>` | `!who` 查看在线管理与权限；`!hide` 切换匿名执法（全服提示隐藏 OP 昵称，且 `!admins` 不可见）；`@` 管理内聊仅在线 OP 接收。 | `imomoe.admin.who`<br>`imomoe.admin.hide`<br>`imomoe.admin.chat` |
| **对局与安全代理** | `imomoe_restart`<br>`imomoe_pause` / `imomoe_unpause`<br>`imomoe_cvar`<br>`imomoe_reload` | `!restart`<br>`!pause` / `!unpause`<br>`!cvar`<br>`!iareload` | `restart`/`pause` 控制当前对局；`cvar` 仅允许读写 `admin.jsonc` 中配置的安全白名单 ConVar；`reload` 热重载 JSONC 配置与公告。 | `imomoe.admin.match`<br>`imomoe.admin.cvar`<br>`imomoe.admin.reload` |
| **社区基础便民** | `imomoe_admins`<br>`imomoe_report`<br>`imomoe_rules`<br>`imomoe_help` | `!admins`<br>`!report` / `say @<内容>`<br>`!rules`<br>`!help` | `!admins` 列出在线非隐身 OP；`!report` 与玩家 `say @` 实时转发在线 OP 内聊并记录 `data/reports.log`；定时聊天公告与命令/规则说明支持可选接入 `imomoe_chat_prefix`。 | 公开可用（`!report` 设防刷冷却） |

#### 2.5 对外暴露的 Plugify API（供 `MapManager` / `VoteManager` / 未来 `FunRounds` 调用）

在 `imomoe_admin.pplugin` 中导出跨插件方法：
- **状态查询**：`IsClientMuted(slot) -> bool`、`IsClientGagged(slot) -> bool`、`IsAdminHidden(slot) -> bool`
- **免疫与目标辅助**：`CanTarget(actorSlot, targetSlot) -> bool`
- **处罚代理**：`KickClient(slot, reason)`、`ApplyBan(actorSlot, targetSlot, minutes, reason)`、`ApplyMute(actorSlot, targetSlot, minutes, reason)`、`ApplyGag(actorSlot, targetSlot, minutes, reason)`
- **管理通知**：`NotifyAdmins(message)`
- **ServerFixes 协同**：`OwnsClientNoclip(slot, pawnHandle) -> bool`，只对 Admin 仍持有的完整 pawn handle 返回 true。

---

### 三、引擎接口补齐与跨插件协同边界

#### 3.1 一期 S2SDK 依赖与二期接口

1. **S2SDK（最低 3.5.2）**：[构建锁](../runtime/s2sdk.json)固定验收用的 fork 和 SourceSDK 提交；替换运行时按 Admin 实际使用的接口校验 ABI。`KickClient` 用原生原因码断连，消息用于服务端诊断；`GetClientListening` / `SetClientListening` 读写听者与发言者之间的语音覆盖；`ServerCommand` 执行固定的对局控制命令。
2. **NativeBase（最低 0.7.0）**：`GetClientUserID` 供 `#userid:` 查找真实引擎 ID；`ForceRespawnClient` 供复活命令使用。打包时用同一份 [NativeBase 绑定清单](../bindings/imomoe_native_base.pplugin) 核验实际依赖包中的命令与 HUD 接口。
3. **管理菜单（0.4.0）**：`!admin` 直接打开 NativeBase 0.7.0+ 的 `custom_hud`。根菜单按权限显示玩家管理、通信管理、服务器与对局；玩家和通信动作进入目标页，服务器动作直接执行。返回键退回一级。冻结、穿墙、禁麦、禁言、双禁以目标当前状态决定执行或解除，并在名字前标注状态；双禁要求同时有禁麦、禁言权限。执行前复核权限、免疫、自指与连接身份。

#### 3.2 与 `Imomoe-ServerFixes-CS2` 的协同约定

1. **禁言（`!gag`）单所有权**：`Imomoe-ServerFixes-CS2` 已持有聊天命令/频率拦截链路，须避免两套插件各自 Hook 同一原生聊天函数造成冲突；同时需放行或正确路由玩家 `say @<举报>` 与 `say_team @<OP内聊>`，防止未授权泄露给普通玩家。
2. **`!noclip` 与 `ServerFixes` noclip 恢复边界**：`Imomoe-ServerFixes-CS2 main@67232f8` 已合入所有权协同。关闭 `sv_cheats` 时仅豁免 Admin 持有的当前 pawn；Admin 在死亡、断线、换图或卸载时回收。
3. **`!team` 换队限流**：`imomoe_team` / `imomoe_swap` 走服务端 `SwitchClientTeam` / `ChangeClientTeam`，不受客户端 `jointeam` 冷却限制。

---

### 四、分阶段实施路线

1. **Phase 1（核心上线）**：
   - 使用 NativeBase 的 `GetClientUserID` 和 `ForceRespawnClient`，并与已合入 noclip 所有权支持的 ServerFixes 协同；
   - 建立 `Imomoe-Admin` Rust Core/Adapter 工程，实现 `plugify-plugin-permissions` 接入、目标选择器、`PunishmentStore`（SQLite + 文件降级）、上述全部一期命令与跨插件 API；
   - 完成双端构建、单元测试及隔离服[双人客户端验收](ACCEPTANCE.md#最后集中验收真实客户端)。
2. **Phase 2（分类菜单与鼠标交互）**：Admin 持有 S2SDK 菜单句柄。每级菜单显示前调用 `SetCustomHudMenuToggle`；「选择后关闭」默认取 `menu.close_on_select`（`true`）。偏好按经验证的 Steam 账号保存，换槽后仍有效，连接结束时清除。切换时更新 SDK 的关闭策略，并通过 `RefreshCustomHudMenu` 原位刷新。连续操作保留当前页与行索引，离线目标原位禁用；目标状态与所选行不符时更换 HUD 并提示重新选择，丢弃旧画面的在途点击。死亡不关闭菜单。后端未注册、导出不可用或服务端未挂载 UI 资源时，用本地化聊天提示说明要求，直接管理命令不受影响。
3. **Phase 3+（独立扩展，按需启动）**：
   - 先建 `Imomoe-VoteManager`，再建 `Imomoe-MapManager`；
   - FunRounds 已可直接使用 `permissions` 检查管理命令；需要执行管理动作时，再考虑接入 Admin API。

---

## English

> **Status**: Phase 1 requirements baseline; see [README.en.md](../README.en.md) for setup and deployment.  
> **Plugin Identity**: `imomoe_admin` (see [`imomoe_admin.pplugin`](../imomoe_admin.pplugin)).  
> **Scope**: Standalone CS2 dedicated-server moderation and community plugin with no hard dependency on `FunRounds`. Future plugins (`FunRounds`, `Imomoe-MapManager`, `Imomoe-VoteManager`) integrate optionally via exported APIs and `plugify-plugin-permissions`.

---

### 1. Ecosystem Architecture

Following SourceMod's small, focused plugin philosophy, the Imomoe CS2 server suite splits responsibilities across loosely coupled Plugify plugins:

- **`Imomoe-Admin` (Phase 1)**: Target resolver, bans/comms/rescue/match moderation, admin duty tools (`!who`, `!hide`, `!a`), public utilities (`!admins`, `!report`, `!rules`, `!help`), and cross-plugin APIs.
- **`Imomoe-MapManager` (Deferred)**: Manual map changes (`!map`, `!nextmap`), workshop map pools, `!rtv`, `!nominate`, and end-of-map votes. **Not included in Phase 1.**
- **`Imomoe-VoteManager` (Deferred)**: Exclusive vote session engine (`!votekick`, `!votemute`, `!vote`) delegating permission/immunity checks and enforcement to `Imomoe-Admin`. **Architecture placeholder only in Phase 1.**

---

### 2. Phase 1 Design

#### 2.1 Permissions & Immunity (`plugify-plugin-permissions`)

1. **Direct Reuse**: `imomoe_admin.pplugin` depends on `permissions >=1.3.1` and `permissions_connector_s2` for users, groups, inheritance, wildcards (`imomoe.admin.*`), expiry, and native `Immunity` (`actor >= target`).
   - Rust bindings are compiled into Admin. When changing its imports, run the [binding generator](../scripts/generate-bindings.ps1) against the target manifests before building.
   - **Permissions Components**: On Linux, use the official `permissions-connector-s2 >=1.0.1` and `permissions-storage >=1.0.3` packages without source patches. Storage preserves existing offline user names and `lastvisit_at`. On Windows, if the DLLs lack [Go TLS fix `35b807d`](https://github.com/golang/go/commit/35b807d), rebuild both with a Go toolchain that includes the fix, without patching the component sources, to avoid `ArbitraryUserPointer` contention.
2. **Admin Policy Layer**:
   - Self-targeting allowlist (`allow_self` in `admin.jsonc`) for commands like `!slap`, `!respawn`, and `!noclip`.
   - RCON / server console always holds full authority and overrides player immunity.
   - Permission namespace: **`imomoe.admin.<action>`** (e.g. `imomoe.admin.ban`, `imomoe.admin.kick`, `imomoe.admin.cvar`, `imomoe.admin.teleport`).

#### 2.2 Target Resolver

Shared across all commands in pure Rust core:
- **Single Targets**: 17-digit SteamID64 (required by offline `imomoe_addban` / `imomoe_unban`), `#userid:N`, `#slot:N`, or a case-insensitive name substring. If a bare `#N` identifies two different players, or a name matches multiple players, Admin lists the candidates instead of acting.
- **Group Selectors** (gated per command via `allow_multi_target`; disabled on high-risk actions like `imomoe_ban`): `@me`, `!@me`, `@all`, `@t`, `@ct`, `@spec`, `@alive`, `@dead`, `@bots`, `@humans`.
- **Immunity Filtering**: Compares immunity per resolved target and skips/blocks protected targets with clear feedback.

#### 2.3 Configuration & Storage

- **JSONC + JSON Schema**: `configs/imomoe_admin/` holds `admin.jsonc`, `announcements.jsonc`, `translations/{zh-CN,en}.jsonc`, and `schemas/*.schema.json`.
- **Storage Drivers**:
  - **SQLite (default)**: `"storage": { "driver": "sqlite", "path": "data/imomoe_admin.db" }` (retains active and historical bans/comms).
  - **File fallback**: `"driver": "file"` persists active restrictions atomically via same-directory temp replacement to `data/bans.json` and `data/comms.json`.

#### 2.4 Phase 1 Command Matrix

| Category | Console (`imomoe_*`) | Chat Aliases (`!` / `/`) | Scope & Notes | Default Permissions |
| :--- | :--- | :--- | :--- | :--- |
| **Kick & Ban** | `imomoe_kick`, `imomoe_ban`, `imomoe_addban`, `imomoe_unban`, `imomoe_banlist` | `!kick`, `!ban`, `!addban`, `!unban`, `!banlist` | Native CS2 disconnect reasons; enforces bans on Steam auth callback; server-side reason & expiry lookup; offline SteamID64 bans & paginated list. | `imomoe.admin.kick`<br>`imomoe.admin.ban`<br>`imomoe.admin.unban` |
| **Comms** | `imomoe_mute`, `imomoe_unmute`, `imomoe_gag`, `imomoe_ungag`, `imomoe_silence`, `imomoe_unsilence`, `imomoe_comms` | `!mute`, `!unmute`, `!gag`, `!ungag`, `!silence`, `!unsilence`, `!comms` | Voice listening override (`mute`), text chat interception (`gag`), combined (`silence`), and player self-query (`!comms`). | `imomoe.admin.mute`<br>`imomoe.admin.gag` |
| **Rescue & Teams** | `imomoe_slay`, `imomoe_slap`, `imomoe_team`, `imomoe_swap`, `imomoe_respawn`, `imomoe_tp`, `imomoe_bring`, `imomoe_goto`, `imomoe_freeze`, `imomoe_unfreeze`, `imomoe_noclip` | `!slay`, `!slap`, `!team`, `!swap`, `!respawn`, `!tp`, `!bring`, `!goto`, `!freeze`, `!unfreeze`, `!noclip` | Slay, slap, server-side team switch/swap, forced respawn, teleport, freeze, and noclip; `freeze`/`noclip` bind to current pawn and reclaim on death, map end, disconnect, and unload. | `imomoe.admin.slay`<br>`imomoe.admin.team`<br>`imomoe.admin.respawn`<br>`imomoe.admin.teleport`<br>`imomoe.admin.cheat` |
| **Admin Duty** | `imomoe_who`, `imomoe_hide`, `imomoe_adminchat` | `!who`, `!hide`, `!a <msg>` / `say_team @<msg>` | Inspect online admins/rights, toggle anonymous duty (`!hide`), and private admin-only chat. | `imomoe.admin.who`<br>`imomoe.admin.hide`<br>`imomoe.admin.chat` |
| **Match & Safety** | `imomoe_restart`, `imomoe_pause`, `imomoe_unpause`, `imomoe_cvar`, `imomoe_reload` | `!restart`, `!pause`, `!unpause`, `!cvar`, `!iareload` | Match control, allowlisted non-cheat ConVar access, and schema-validated hot reload. | `imomoe.admin.match`<br>`imomoe.admin.cvar`<br>`imomoe.admin.reload` |
| **Community** | `imomoe_admins`, `imomoe_report`, `imomoe_rules`, `imomoe_help` | `!admins`, `!report` / `say @<msg>`, `!rules`, `!help` | List non-hidden admins, cooldown-protected reports logged to `data/reports.log`, rules, help, and scheduled announcements (optional `imomoe_chat_prefix`). | Public |

#### 2.5 Exported Plugify API

Exported in `imomoe_admin.pplugin`:
- `IsClientMuted(slot) -> bool`, `IsClientGagged(slot) -> bool`, `IsAdminHidden(slot) -> bool`
- `CanTarget(actorSlot, targetSlot) -> bool`
- `KickClient(slot, reason)`, `ApplyBan(actorSlot, targetSlot, minutes, reason) -> bool`, `ApplyMute(actorSlot, targetSlot, minutes, reason) -> bool`, `ApplyGag(actorSlot, targetSlot, minutes, reason) -> bool`
- `NotifyAdmins(message)`
- `OwnsClientNoclip(slot, pawnHandle) -> bool`

---

### 3. Engine Extensions & Cross-Plugin Boundaries

- **S2SDK / NativeBase**: Admin requires S2SDK `>=3.5.2` and NativeBase `>=0.7.0`. Reproducible validation pins the S2SDK fork `3.5.2@86efb99` (SourceSDK `e4e7260`). Packaging checks the actual NativeBase ZIP against the [single consumer descriptor](../bindings/imomoe_native_base.pplugin) for both command and HUD imports.
- **`Imomoe-ServerFixes-CS2` Cooperation**:
  - Gagging routes through S2SDK command listeners without double-hooking ServerFixes's chat admission hook.
  - `Imomoe-ServerFixes-CS2 main@67232f8` includes noclip ownership support so `sf_noclip_reset 1` preserves only Admin-owned `noclip` on the active pawn handle.
  - `imomoe_team` / `imomoe_swap` call server-side `SwitchClientTeam` / `ChangeClientTeam`, bypassing client `jointeam` rate limits.

---

### 4. Roadmap

1. **Phase 1**: Core moderation, `permissions` integration, SQLite/file stores, dual-platform builds, and [two-client live acceptance](ACCEPTANCE.md#final-multi-client-acceptance-checklist). General player menus work independently of Admin.
2. **Phase 2 (Admin 0.4.0)**: `!admin` opens NativeBase 0.7.0+ `custom_hud` directly. Root categories and actions are permission-filtered. Player and comms actions open a target list; server actions run immediately. Back returns one level. Freeze, noclip, mute, gag and silence show their current state; silence requires both mute and gag permissions. Execution rechecks permission, immunity, self-targeting and connection identity. Every view configures the footer via `SetCustomHudMenuToggle` before display. The checkbox defaults to `menu.close_on_select` (`true`); changes follow the authenticated Steam account across slot moves until its session ends. Clicking updates SDK close behavior and redraws in place via `RefreshCustomHudMenu`. Stay-open preserves pages and row indices and disables departed targets. A stale target state opens a new HUD and asks the admin to select again so delayed clicks cannot apply the opposite action. Death does not close the menu. If the backend, exports or server-mounted UI resources are unavailable, chat explains the requirements and direct commands remain usable.
3. **Phase 3+**: Standalone `Imomoe-VoteManager` and `Imomoe-MapManager`. FunRounds already checks command permissions directly through `permissions`; using Admin to execute moderation actions remains optional.
