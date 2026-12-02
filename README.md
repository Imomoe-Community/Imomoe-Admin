<div align="center">

# Imomoe Admin (`imomoe_admin`)

[![License: AGPL v3](https://img.shields.io/badge/License-AGPL_v3-blue.svg)](LICENSE)
[![Rust: 1.100.0](https://img.shields.io/badge/Rust-1.100.0%20(2024)-orange.svg)](.github/workflows/ci.yml)
[![CS2: Compatible](https://img.shields.io/badge/CS2-Dedicated%20Server-black.svg)](https://www.counter-strike.net/)
[![Platform: Plugify](https://img.shields.io/badge/Plugify-v3.1.0%2B-purple.svg)](https://github.com/untrustedmodders/plugify)
[![CI](https://github.com/Imomoe-Community/Imomoe-Admin/actions/workflows/ci.yml/badge.svg)](https://github.com/Imomoe-Community/Imomoe-Admin/actions/workflows/ci.yml)

**面向 Counter-Strike 2 专用服务端的独立 Plugify 管理与社区插件**<br>
<sub><sup>An independent Plugify moderation and community plugin for Counter-Strike 2 dedicated servers.</sup></sub>

**双语 / Bilingual** · [English](README.en.md)

</div>

---

### 项目简介 / Overview

**imomoe_admin** 是面向 Counter-Strike 2 (CS2) 专用服务端的独立 Rust [Plugify](https://github.com/untrustedmodders/plugify) 管理插件。玩家可用 `!admins` 查看在线管理，用 `!report <内容>` 或 `say @<内容>` 私下举报；管理权限、分组继承与免疫体系直接复用 `permissions`。
<sub><sup>**imomoe_admin** is a standalone Rust [Plugify](https://github.com/untrustedmodders/plugify) moderation plugin for CS2 dedicated servers. Players can find online admins with `!admins` and send private reports with `!report <message>` or `say @<message>`, while permissions, inheritance, and immunity are handled by `permissions`.</sup></sub>

---

### 环境要求 / Prerequisites

| 组件 / <sub><sup>Component</sup></sub> | 版本与说明 / <sub><sup>Requirement & Notes</sup></sub> |
| :--- | :--- |
| **Plugify 框架**<br><sub><sup>Plugify Host</sup></sub> | `v3.1.0+`，需加载 Rust / Go 语言模块、PolyHook、Configs 与 Translations。<br><sub><sup>`v3.1.0+` with Rust and Go language modules, PolyHook, Configs, and Translations.</sup></sub> |
| **S2SDK** | 运行最低 `3.5.2`。本仓可复现验收构建固定 fork `3.5.2@86efb99`（SourceSDK `e4e7260`），导出 ABI 与官方 `v3.5.2` 一致，无自定义导出。<br><sub><sup>Runtime minimum `3.5.2`. Reproducible candidate builds pin fork `3.5.2@86efb99` (SourceSDK `e4e7260`), with the official `v3.5.2` export ABI and no custom exports.</sup></sub> |
| **NativeBase** | 运行最低 `0.4.0`；默认打包配对为 `0.7.0`，鼠标菜单要求 `0.7.0+`。Admin 不依赖 FunRounds。<br><sub><sup>Runtime minimum: `0.4.0`. Default package pairing: `0.7.0`. The mouse menu requires `0.7.0` or later. Admin does not require FunRounds.</sup></sub> |
| **Permissions** | `permissions >=1.3.1`、`translations >=1.1.0`、`permissions-connector-s2 >=1.0.1` 与 `permissions-storage >=1.0.3`。<br><sub><sup>`permissions >=1.3.1`, `translations >=1.1.0`, `permissions-connector-s2 >=1.0.1`, and `permissions-storage >=1.0.3`.</sup></sub> |
| **ServerFixes（可选）**<br><sub><sup>ServerFixes (Optional)</sup></sub> | 若启用 `sf_noclip_reset 1`，请使用包含 `Imomoe-ServerFixes-CS2 main@67232f8` 的构建，该提交已合入 noclip 所有权协同。<br><sub><sup>When `sf_noclip_reset 1` is enabled, use a build containing `Imomoe-ServerFixes-CS2 main@67232f8`, which includes noclip ownership support.</sup></sub> |
| **Chat Prefix（可选）**<br><sub><sup>Chat Prefix (Optional)</sup></sub> | [Imomoe Chat Prefix](https://github.com/Imomoe-Community/Imomoe-Chat-Prefix)（`imomoe_chat_prefix >=0.1.0`）；未安装时规则、帮助与定时公告以原文发送。<br><sub><sup>`imomoe_chat_prefix >=0.1.0`; when absent, rules, help, and scheduled announcements are sent without a prefix.</sup></sub> |

> [!IMPORTANT]
> - **权限提示 / Permission hints**：`s2sdk >=3.5.2`、`translations >=1.1.0` 与 `permissions-connector-s2 >=1.0.1` 已原生处理缺译回退，无需额外源码补丁。<br><sub><sup>`s2sdk >=3.5.2`, `translations >=1.1.0`, and `permissions-connector-s2 >=1.0.1` handle translation fallback natively without source patches.</sup></sub>
> - **Windows 同载 / Windows co-loading**：若两份 DLL 未包含 [Go TLS 修复 `35b807d`](https://github.com/golang/go/commit/35b807d)，按下方步骤重编两份 DLL，无需修改组件源码。<br><sub><sup>If the Windows DLLs lack the Go TLS fix, rebuild both as described below without patching the component sources.</sup></sub>
> - **离线免疫查询 / Offline immunity**：`permissions-storage >=1.0.3` 原生保留既有昵称和 `lastvisit_at`。<br><sub><sup>`permissions-storage >=1.0.3` preserves stored names and `lastvisit_at` during offline lookups.</sup></sub>

> [!NOTE]
> `permissions` 1.3.1 先检查玩家临时节点，再检查永久节点。临时通配（如 `imomoe.admin.*`）会覆盖永久单项拒绝；临时提权时建议仅授予实际需要的节点。<br><sub><sup>`permissions` 1.3.1 checks temporary permissions before permanent ones; temporary wildcards override permanent denies.</sup></sub>

---

### 安装与部署 / Installation

1. 从官方来源准备 [S2-Launcher 2.5.8](https://github.com/untrustedmodders/plugify-source2-launcher/releases/tag/v2.5.8) / [Plugify](https://github.com/untrustedmodders/plugify)、[Rust module 1.3.0](https://github.com/untrustedmodders/plugify-module-rust/releases/tag/v1.3.0)、[C++ module 2.4.5](https://github.com/untrustedmodders/plugify-module-cpp/releases/tag/v2.4.5)、[PolyHook 2.5.9](https://github.com/untrustedmodders/plugify-plugin-polyhook/releases/tag/v2.5.9)、[Configs 2.1.2](https://github.com/untrustedmodders/plugify-plugin-configs/releases/tag/v2.1.2)。Admin 另需 [Go module](https://github.com/untrustedmodders/plugify-module-golang/releases)、[Permissions](https://github.com/untrustedmodders/plugify-plugin-permissions/releases)、[Translations 1.1.0+](https://github.com/untrustedmodders/plugify-plugin-translations/releases)、[permissions-connector-s2 1.0.1+](https://github.com/fr0nch/permissions-connector-s2/releases) 与 [permissions-storage 1.0.3+](https://github.com/fr0nch/permissions-storage/releases)。Linux 直接安装两份官方权限包；Windows 若需重编，仅替换下方说明的动态库。
2. 正常停服。安装与服务器平台匹配且满足上表最低版本的 S2SDK / NativeBase；Admin ZIP 不携带共享插件和权限组件。新候选先用同一版 `scripts/package.py --dependency-dir` 校验实际 ZIP 版本与消费 ABI。
3. 若 FunRounds 已使用同一配对，只装 Admin 和缺少的权限组件。切换配对时，先确认现有消费者也支持新配对，并把被替换的同名 SDK 或旧 `funrounds_native` 移出扫描目录。覆盖官方文件后再运行 `mamba update --all` 不受支持。
4. 保留现有配置、公告和数据。回退单独加装的 Admin 时停服撤下 Admin，保留其他消费者仍用的共享依赖。退回旧 provider 时还原整组旧消费者、SDK、provider 和配置。

升级到 **0.4.0** 时，从现有 `admin.jsonc` 中移除 `menu.backend`，保留 `menu.close_on_select`；将 `menu_unavailable` 合并到自定义的中英文翻译，换用新版[通用 UI Addon](ui-addon/README.md)。<br><sub><sup>When upgrading to 0.4.0, remove `menu.backend` from existing configs, keep `menu.close_on_select`, merge `menu_unavailable` into both custom locales, and update the UI addon.</sup></sub>

只构建并打包 Admin（Windows 示例）：

```text
cargo build --release --workspace --locked
python scripts/package.py --platform windows-x64 --binary target/release/imomoe_admin.dll --archive dist/imomoe-admin-0.4.0-windows-x64.zip
```

#### 权限组件复建 / Rebuild permissions

Linux 直接使用官方 [connector 1.0.1+](https://github.com/fr0nch/permissions-connector-s2/releases) 与 [storage 1.0.3+](https://github.com/fr0nch/permissions-storage/releases) 包，两者均无需源码补丁。Windows 重编脚本固定使用 connector `1.0.1`、storage `1.0.3` 的上游源码，不打补丁；保留官方包的清单与默认资源，只替换库。<br><sub><sup>On Linux, use the official connector 1.0.1+ and storage 1.0.3+ packages as-is. The Windows rebuild uses unpatched upstream connector `1.0.1` and storage `1.0.3` sources. Keep the official manifests and resources; replace only the libraries.</sup></sub>

复建需要 PowerShell 7.5+、curl、tar 和新输出目录。Windows x64 使用 Go 1.27.4 引导编译器和 MinGW-w64 UCRT64 GCC（实测 16.2.0）；入口先复建带 TLS 修复的 Go。<br><sub><sup>Rebuilds require PowerShell 7.5+, curl, tar, and a fresh output directory. On Windows x64, use Go 1.27.4 to bootstrap the fixed Go toolchain and MinGW-w64 UCRT64 GCC (verified with 16.2.0).</sup></sub>

```powershell
$out = Join-Path $env:TEMP 'imomoe-windows-permissions'
./scripts/build-windows-permissions.ps1 -OutputDirectory $out `
    -BootstrapGoRoot 'C:\Program Files\Go' -Gcc 'C:\msys64\ucrt64\bin\gcc.exe'
```

如需在 Linux x64 从源码复现构建，在 Steam Runtime Sniper 中使用 Go 1.27.4 和 GCC 10。将 `/path/to/go/bin/go` 换成实际 Go 路径。<br><sub><sup>For an optional Linux x64 source build, use Go 1.27.4 and GCC 10 in Steam Runtime Sniper. Substitute the path to your Go executable.</sup></sub>

```sh
DOTNET_SYSTEM_GLOBALIZATION_INVARIANT=1 pwsh -NoProfile -File ./scripts/build-permissions.ps1 \
    -OutputDirectory /tmp/imomoe-linux-permissions -Go /path/to/go/bin/go -Gcc /usr/bin/gcc-10
```

Sniper 容器内不能联网时，在联网主机用同一脚本的 `-DownloadOnly -OutputDirectory <源码目录>` 预下载官方归档；将该目录挂入容器并给构建命令添加 `-SourceDirectory <容器内源码目录>`。离线容器还需已填充的 Go 模块缓存（`GOMODCACHE`）。<br><sub><sup>For an offline Sniper container, use `-DownloadOnly -OutputDirectory <source-dir>` on the networked host, mount those archives, and add `-SourceDirectory <mounted-source-dir>` to the build command. Supply a populated Go module cache (`GOMODCACHE`) too.</sup></sub>

若已复建，停服后将输出的 `libpermissions-connector-s2` 和 `libpermissions-storage`（Windows 为 `.dll`、Linux 为 `.so`）放到各自官方包现有的 `bin/`。保留配置、SQLite 数据和原二进制以便回退；每个组件只加载一份。启动后用 `plg plugins` 确认 `permissions`、`permissions_connector_s2`、`permissions_storage` 和 `imomoe_admin` 均为 `Running`，再用服务端控制台的 `perms_groups` 确认能读到 SQLite 分组。<br><sub><sup>If you rebuilt the libraries, stop the server and replace the two DLLs or SOs in their existing package `bin/` directories. Keep configuration, SQLite data and rollback files. Load only one copy of each plugin, then check that all four are running and that `perms_groups` shows SQLite groups.</sup></sub>

### 常用操作与目标选择 / Usage & Target Resolution

全部 35 条控制台命令、聊天别名与默认权限节点见 [一期命令矩阵](docs/SPEC.md#24-一期命令矩阵控制台统一-imomoe_-前缀) / See the [Phase 1 Command Matrix](docs/SPEC.md#24-一期命令矩阵控制台统一-imomoe_-前缀) for all 35 commands and permission nodes:

- **管理菜单 / Admin Menu**：在游戏内输入 `!admin` 或 `imomoe_admin` 直接打开鼠标菜单，死亡后也能使用。玩家与通信管理按「分类 → 动作 → 玩家」选择；服务器与对局动作直接执行。返回键退回一级。<br><sub><sup>Open the mouse menu with `!admin` or `imomoe_admin`, even while dead. Choose a category, an action, then a player; Server & Match actions run directly. Back returns one level.</sup></sub>
- **连续操作 / Stay Open**：各级菜单底部都有「选择后关闭」，默认勾选。取消勾选后可在当前页连续执行动作；偏好跟随本次 Steam 连接。服主可用 `menu.close_on_select: false` 设置默认值。冻结、穿墙、禁麦、禁言和双禁的状态显示在目标名前。<br><sub><sup>Every menu level has a Close after action checkbox, checked by default. Uncheck it to stay on the current page after actions. The preference follows your Steam connection. Set `menu.close_on_select: false` to make stay-open the default. Active states appear next to player names.</sup></sub>
- **UI 资源 / UI Addon**：服务端安装 NativeBase 0.7.0+，并与客户端挂载同一份新版[通用 UI Addon](ui-addon/README.md)。菜单打不开时，直接管理指令（如 `!slay`、`!freeze`、`!kick`）仍可使用。<br><sub><sup>Use NativeBase 0.7.0+ and mount the updated UI addon on the server and client. If the menu is unavailable, direct commands such as `!slay`, `!freeze`, and `!kick` still work.</sup></sub>
- **封禁与解封 / Bans & Unbans**：`imomoe_ban "player name" 2h <原因>` 封禁在线目标；`imomoe_addban <SteamID64> 7d <原因>` 录入离线封禁（省略时长使用默认值，`0` 表示永久）。对离线账号操作前会加载并比对 `permissions` 免疫度；客户端断连时显示 CS2 原生提示，管理员可用 `imomoe_banlist` 查询原因与到期时间。<br><sub><sup>`imomoe_ban` bans an online player and `imomoe_addban` records an offline SteamID64 ban (`0` = permanent). Offline targets also check `permissions` immunity; admins query reasons and expiry with `imomoe_banlist`.</sup></sub>
- **通信管控与目标定位 / Comms & Selectors**：`!silence #slot:4 10m` 同时禁麦与禁言（需 `imomoe.admin.mute` 与 `imomoe.admin.gag`）。可用 `#userid:12` 精确匹配引擎 userid；裸 `#12` 同时匹配 slot 与 userid，若命中多个候选则拒绝执行。<br><sub><sup>`!silence #slot:4 10m` applies both mute and gag. Use `#userid:12` for an exact engine userid; bare `#12` rejects execution if both a slot and a userid match.</sup></sub>
- **私聊与举报 / Admin Chat & Reports**：`!a <消息>` 或 `say_team @<消息>` 仅发送给拥有 `imomoe.admin.chat` 的在线管理；玩家通过 `say @<内容>` 或 `!report <内容>` 举报，消息不会留在公开聊天。<br><sub><sup>`!a` or `say_team @` reaches online admins with `imomoe.admin.chat`; player `say @` and `!report` never leak into public chat.</sup></sub>
- **救场与调队 / Rescue & Team Control**：`!tp <目标> <目的地>`、`!bring <目标>` 与 `!goto <目的地>` 要求两端均存活。`!team` 支持 `t`、`ct`、`spec`；`!swap` 在 T / CT 间切换。<br><sub><sup>Teleport commands require both endpoints to be alive. `!team` accepts `t`, `ct`, or `spec`; `!swap` toggles between T and CT.</sup></sub>

---

### 配置、存储与热重载 / Configuration & Storage

- **配置文件 / Config Files**：[admin.jsonc](configs/imomoe_admin/admin.jsonc) 配置存储驱动、默认时长、自指策略、ConVar 白名单、举报限流与审计开关；[announcements.jsonc](configs/imomoe_admin/announcements.jsonc) 配置规则、帮助与定时公告；按客户端语言选用 [zh-CN.jsonc](configs/imomoe_admin/translations/zh-CN.jsonc) 或 [en.jsonc](configs/imomoe_admin/translations/en.jsonc)。仓库仅保留通用默认值，本地覆盖副本可使用 `.gitignore` 排除的 `*.local.jsonc` / `*.private.jsonc`。<br><sub><sup>Repo keeps generic defaults only; place server overrides in deployment configs or ignored `*.local.jsonc` / `*.private.jsonc`.</sup></sub>
- **安全热重载 / Validated Reload**：`imomoe_reload` / `!iareload` 仅在全部 JSONC 配置与翻译通过 Schema 校验时替换当前配置；更换存储驱动或数据库路径需重启插件。<br><sub><sup>`imomoe_reload` / `!iareload` swaps config atomically only after all JSONC and translation schemas pass; changing storage driver or DB path requires a plugin restart.</sup></sub>
- **持久化目录 / Instance Storage**：所有状态均写入 Plugify 数据目录下的 `imomoe_admin/`：默认 SQLite 使用 `data/imomoe_admin.db`（保留历史），文件驱动使用 `data/bans.json` 与 `data/comms.json`（仅有效处罚）；举报固定写入 `data/reports.log`，可选审计写入 `data/audit.log`。<br><sub><sup>Stored under `<plugify-data>/imomoe_admin/`: SQLite (`data/imomoe_admin.db`, keeps history) or file driver (`data/bans.json`, `data/comms.json`, active only), plus `data/reports.log` and optional `data/audit.log`.</sup></sub>

---

### Plugify API

只在游戏主线程调用 [imomoe_admin.pplugin](imomoe_admin.pplugin) 中的导出方法 / Call these exports on the game thread only:

| 方法 / <sub><sup>Method</sup></sub> | 说明 / <sub><sup>Description</sup></sub> |
| :--- | :--- |
| `IsClientMuted(slot)` | 查询指定槽位当前是否处于语音禁麦状态。<br><sub><sup>Returns whether the slot currently has an active voice mute.</sup></sub> |
| `IsClientGagged(slot)` | 查询指定槽位当前是否处于文字禁言状态。<br><sub><sup>Returns whether the slot currently has an active text gag.</sup></sub> |
| `IsAdminHidden(slot)` | 查询指定管理员槽位是否处于匿名执勤状态。<br><sub><sup>Returns whether the admin slot is currently in anonymous duty mode.</sup></sub> |
| `CanTarget(actorSlot, targetSlot)` | 查询原生免疫比较结果；调用方仍需自行校验权限。<br><sub><sup>Checks native immunity between actor and target; callers must still verify permissions.</sup></sub> |
| `KickClient(slot, reason)` | 受信插件踢出执行接口；调用前须由调用方完成权限与免疫校验。<br><sub><sup>Trusted kick primitive; caller must enforce permissions and immunity beforehand.</sup></sub> |
| `ApplyBan(actorSlot, targetSlot, minutes, reason)` | 按管理节点、免疫与自指规则执行封禁；`actorSlot = -1` 代表服务端，`minutes = 0` 表示永久。<br><sub><sup>Applies a ban enforcing permissions, immunity, and self-target rules (`-1` = server, `0` = permanent).</sup></sub> |
| `ApplyMute(actorSlot, targetSlot, minutes, reason)` | 按管理节点、免疫与自指规则执行禁麦；`actorSlot = -1` 代表服务端，`minutes = 0` 表示永久。<br><sub><sup>Applies a mute enforcing permissions, immunity, and self-target rules (`-1` = server, `0` = permanent).</sup></sub> |
| `ApplyGag(actorSlot, targetSlot, minutes, reason)` | 禁止目标使用文字聊天；复用禁言权限、免疫与自指规则，参数约定与 `ApplyMute` 一致。<br><sub><sup>Blocks the target's text chat using gag permission, immunity, and self-target rules. Arguments follow `ApplyMute`.</sup></sub> |
| `NotifyAdmins(message)` | 向具备 `imomoe.admin.chat` 的在线管理员发送通知消息。<br><sub><sup>Broadcasts a notification to online admins holding `imomoe.admin.chat`.</sup></sub> |
| `OwnsClientNoclip(slot, pawnHandle)` | 与 ServerFixes 协同，按当前完整 pawn handle 判定是否由 Admin 持有 `noclip`。<br><sub><sup>Returns `true` only when Admin currently owns `noclip` on that exact pawn handle.</sup></sub> |

---

### 构建与开发 / Building & Development

本仓库使用 Rust 2024 Edition，CI 工具链固定为 `1.100.0`（见 [.github/workflows/ci.yml](.github/workflows/ci.yml)）。提交改动前运行标准门禁与离线配置校验（PowerShell `7.5+`）：
<sub><sup>Built on Rust 2024 Edition with toolchain `1.100.0` in CI. Run all gates and offline schema validation (PowerShell `7.5+`) before submitting changes:</sup></sub>

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo run --locked -p imomoe-admin-plugin --example menu_schema -- --check
pwsh -File ./scripts/validate-config.ps1
cargo build --release --workspace --locked
```

使用服务端实际加载的清单重新生成强类型绑定 / Regenerate typed bindings against live server manifests:

```powershell
./scripts/generate-bindings.ps1 -Generator <plugify-gen> -S2SdkManifest <s2sdk.pplugin> -NativeBaseManifest <imomoe_native_base.pplugin> -PermissionsManifest <permissions.pplugin>
```

- [需求与架构规格 / Spec](docs/SPEC.md) · [一期验收清单 / Acceptance](docs/ACCEPTANCE.md) · [双人实测清单 / Live Checklist](docs/ACCEPTANCE.md#最后集中验收真实客户端)
- [贡献指南 / Contributing](CONTRIBUTING.md) · [安全通告 / Security](SECURITY.md) · [版本记录 / Changelog](CHANGELOG.md)

---

### 开源协议与作者 / License & Author

- **作者 / Author**：Mai Ooizumi ([@Mai-Ooizumi](https://github.com/Mai-Ooizumi))
- **开源协议 / License**：GNU Affero General Public License v3.0 or later ([AGPL-3.0-or-later](LICENSE))
