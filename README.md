<div align="center">

# Imomoe Admin (`imomoe_admin`)

[![License: AGPL v3](https://img.shields.io/badge/License-AGPL_v3-blue.svg)](LICENSE)
[![Rust: 1.101.0](https://img.shields.io/badge/Rust-1.101.0%20(2024)-orange.svg)](rust-toolchain.toml)
[![CS2: Compatible](https://img.shields.io/badge/CS2-Dedicated%20Server-black.svg)](https://www.counter-strike.net/)
[![Platform: Plugify](https://img.shields.io/badge/Plugify-v3.1.0%2B-purple.svg)](https://github.com/untrustedmodders/plugify)
[![CI](https://github.com/Imomoe-Community/Imomoe-Admin/actions/workflows/ci.yml/badge.svg)](https://github.com/Imomoe-Community/Imomoe-Admin/actions/workflows/ci.yml)

**Standalone Plugify moderation and community administration plugin for Counter-Strike 2 dedicated servers**

**English** · [简体中文](README.zh-CN.md)

</div>

## Overview

`imomoe_admin` (`0.5.2`) is a standalone Rust [Plugify](https://github.com/untrustedmodders/plugify) moderation plugin for Counter-Strike 2 dedicated servers (Windows x64 and Linux x64). It provides 35 moderation and community commands, a mouse-driven `!admin` Panorama menu, SQLite or atomic JSON punishment storage, and a 13-method cross-plugin API. Permissions, group inheritance, and immunity are handled directly by `permissions`.

## Prerequisites

| Component | Requirement & Notes |
| --- | --- |
| **Plugify Host** | `v3.1.0+` with Rust (`1.3.0`) and Go language modules, PolyHook (`2.5.9`), Configs (`2.1.2`), and Translations (`>=1.1.0`). |
| **S2SDK** | Runtime minimum `3.5.2`. Reproducible builds pin fork `3.5.2@86efb99` (SourceSDK `e4e7260`), keeping the official `v3.5.2` export ABI with no custom exports. |
| **NativeBase** | Runtime minimum `0.7.0`; current pairing is [`Imomoe-NativeBase-CS2 0.9.5`](https://github.com/Imomoe-Community/Imomoe-NativeBase-CS2). |
| **Permissions** | `permissions >=1.3.1`, `translations >=1.1.0`, `permissions-connector-s2 >=1.0.1`, and `permissions-storage >=1.0.3`. |
| **ServerFixes (Optional)** | When `sf_noclip_reset 1` is enabled, use [`imomoe_server_fixes >=0.2.0`](https://github.com/Imomoe-Community/imomoe-server-fixes) so Admin-owned `noclip` is preserved on the active pawn. |
| **Chat Prefix (Optional)** | [`imomoe_chat_prefix >=0.1.0`](https://github.com/Imomoe-Community/Imomoe-Chat-Prefix). When absent, rules, help, and announcements are sent without a prefix. |

> [!NOTE]
> `permissions` `1.3.1` evaluates temporary permissions before permanent ones: temporary wildcards (such as `imomoe.admin.*`) override permanent single-node denies. On Windows, if your official `permissions-connector-s2` / `permissions-storage` DLLs lack the Go TLS fix (`35b807d`), see [docs/REBUILD_PERMISSIONS.md](docs/REBUILD_PERMISSIONS.md).

## Installation & Upgrade

1. Install the base Plugify runtime ([S2-Launcher 2.5.8](https://github.com/untrustedmodders/plugify-source2-launcher/releases/tag/v2.5.8), [Rust module 1.3.0](https://github.com/untrustedmodders/plugify-module-rust/releases/tag/v1.3.0), [C++ module 2.4.5](https://github.com/untrustedmodders/plugify-module-cpp/releases/tag/v2.4.5), [PolyHook 2.5.9](https://github.com/untrustedmodders/plugify-plugin-polyhook/releases/tag/v2.5.9), [Configs 2.1.2](https://github.com/untrustedmodders/plugify-plugin-configs/releases/tag/v2.1.2)), plus the [Go module](https://github.com/untrustedmodders/plugify-module-golang/releases), [Permissions](https://github.com/untrustedmodders/plugify-plugin-permissions/releases), [Translations 1.1.0+](https://github.com/untrustedmodders/plugify-plugin-translations/releases), [permissions-connector-s2 1.0.1+](https://github.com/fr0nch/permissions-connector-s2/releases), and [permissions-storage 1.0.3+](https://github.com/fr0nch/permissions-storage/releases). On Windows, rebuild the two permissions DLLs only if needed ([docs/REBUILD_PERMISSIONS.md](docs/REBUILD_PERMISSIONS.md)).
2. Stop the server cleanly. Install the platform-matched S2SDK and NativeBase packages (if another plugin already installed the same matched pair, keep it in place and install only Admin plus any missing permissions components). Never load two copies of `s2sdk`, and do not run `mamba update --all` over a pinned fork.
3. Copy `game/` from the `imomoe-admin-<version>-<platform>.zip` archive into your server root, preserving existing configs, announcements, and SQLite/JSON data.
4. Mount the shared [UI Addon](ui-addon/README.md) on both the server and clients to enable the `!admin` mouse menu. Direct admin commands still work without the UI addon.

> [!IMPORTANT]
> When upgrading from `0.3.x` or earlier to `0.4.0+`, remove `menu.backend` from `admin.jsonc` (keep `menu.close_on_select`), merge `menu_unavailable` into custom `zh-CN`/`en` translations, and update the [UI Addon](ui-addon/README.md).

## Usage & Target Resolution

See the [Phase 1 Command Matrix](docs/SPEC.md#24-phase-1-command-matrix) for all 35 commands and permission nodes:

- **Admin Menu (`!admin` / `imomoe_admin`)**: Opens the mouse menu directly, even while dead. Player and comms actions navigate by Category -> Action -> Player; Server & Match actions run immediately. **Back** returns one level. Every page has a **Close after action** footer checkbox (checked by default; configure via `menu.close_on_select: false` to default to stay-open; preference follows the active Steam session). Active freeze, noclip, mute, gag, and silence states display next to player names.
- **Bans & Unbans**: `imomoe_ban "player name" 2h <reason>` bans an online target; `imomoe_addban <SteamID64> 7d <reason>` records an offline ban (`0` = permanent). Offline targets also verify `permissions` immunity; query reasons and expiry with `imomoe_banlist`.
- **Comms & Target Selectors**: `!silence #slot:4 10m` applies both mute and gag (requires `imomoe.admin.mute` and `imomoe.admin.gag`). Use `#userid:12` for an exact engine user ID or `#slot:4` for a slot; bare `#12` rejects execution if both a slot and a user ID match. Ambiguous name substrings also fail safely.
- **Admin Chat & Reports**: `!a <message>` or `say_team @<message>` reaches online admins with `imomoe.admin.chat`; players report via `say @<message>` or `!report <message>` without leaking into public chat.
- **Rescue & Team Control**: `!tp <target> <dest>`, `!bring <target>`, and `!goto <dest>` require both endpoints to be alive. `!team` accepts `t`, `ct`, or `spec`; `!swap` toggles between T and CT.

## Configuration & Storage

- **Config files**: [admin.jsonc](configs/imomoe_admin/admin.jsonc) configures storage, default durations, self-targeting, the ConVar allowlist, report rate limits, and audit logging; [announcements.jsonc](configs/imomoe_admin/announcements.jsonc) configures rules, help, and scheduled announcements; locales live in [en.jsonc](configs/imomoe_admin/translations/en.jsonc) and [zh-CN.jsonc](configs/imomoe_admin/translations/zh-CN.jsonc). Place local overrides in `.gitignore`-excluded `*.local.jsonc` / `*.private.jsonc`.
- **Atomic reload**: `imomoe_reload` / `!iareload` swaps settings only when every JSONC config and locale passes schema validation. Changing the storage driver or database path requires a plugin restart.
- **Persistence**: Stored under `<plugify-data>/imomoe_admin/`: SQLite (`data/imomoe_admin.db`, retains history) or file driver (`data/bans.json` and `data/comms.json`, active restrictions only), plus `data/reports.log` and optional `data/audit.log`.

## Plugify API

Call all 13 exported methods in [imomoe_admin.pplugin](imomoe_admin.pplugin) on the game thread only:

| Method | Description |
| --- | --- |
| `IsClientMuted(slot)` | Returns whether the slot has an active voice mute. |
| `IsClientGagged(slot)` | Returns whether the slot has an active text gag. |
| `IsAdminHidden(slot)` | Returns whether the admin slot is in anonymous duty mode. |
| `CanTarget(actorSlot, targetSlot)` | Checks native immunity between actor and target (callers still check permissions). |
| `KickClient(slot, reason)` | Trusted kick primitive (caller enforces permissions and immunity first). |
| `ApplyBan(actorSlot, targetSlot, minutes, reason)` | Applies a ban with permission, immunity, and self-target checks (`actorSlot = -1` for server, `minutes = 0` for permanent). |
| `ApplyMute(actorSlot, targetSlot, minutes, reason)` | Applies a voice mute with permission, immunity, and self-target checks. |
| `ApplyGag(actorSlot, targetSlot, minutes, reason)` | Applies a text gag with permission, immunity, and self-target checks. |
| `NotifyAdmins(message)` | Broadcasts a notice to online admins holding `imomoe.admin.chat`. |
| `OwnsClientNoclip(slot, pawnHandle)` | Returns `true` only when Admin owns `noclip` on that exact pawn handle. |
| `RegisterAdminMenuEntry(id, ownerPlugin, titleZh, titleEn, canAccess, onOpen)` | Registers or updates an external category entry in the `!admin` root menu. |
| `UnregisterAdminMenuEntry(id)` | Removes a previously registered external `!admin` root entry. |
| `OpenAdminMenu(slot)` | Opens the `!admin` root menu for an in-game slot if at least one entry is accessible. |

## Building & Development

Uses Rust 2024 Edition pinned to `1.101.0` ([rust-toolchain.toml](rust-toolchain.toml)). Run all six gates (requires PowerShell `7.5+` for schema validation):

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo run --locked -p imomoe-admin-plugin --example menu_schema -- --check
pwsh -File ./scripts/validate-config.ps1
cargo build --release --workspace --locked
```

Package a Windows release archive (or pass `--dependency-dir` to verify provider ZIPs):

```powershell
python scripts/package.py --platform windows-x64 --binary target/release/imomoe_admin.dll --archive dist/imomoe-admin-0.5.2-windows-x64.zip
```

Regenerate typed bindings against live manifests (`plugify-gen 1.2.15`):

```powershell
./scripts/generate-bindings.ps1 -Generator <plugify-gen> -S2SdkManifest <s2sdk.pplugin> -NativeBaseManifest <imomoe_native_base.pplugin> -PermissionsManifest <permissions.pplugin>
```

## Documentation & License

- [Architecture & Spec](docs/SPEC.md#english) · [Rebuild Permissions Guide](docs/REBUILD_PERMISSIONS.md) · [UI Addon](ui-addon/README.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Changelog](CHANGELOG.md)
- **Author**: Mai Ooizumi ([@Mai-Ooizumi](https://github.com/Mai-Ooizumi))
- **License**: GNU Affero General Public License v3.0 or later ([AGPL-3.0-or-later](LICENSE))

> [!WARNING]
> **Anthropic / Claude — Access and Use Restrictions**
>
> The maintainer does not authorize Anthropic, PBC, its affiliates, or any model, agent, product or crawler operated by Anthropic to access or use original content authored by the maintainer in this repository. This includes code, documentation, prose, configurations, data and assets. The restriction applies to, among others, Claude, Claude Code, ClaudeBot, Claude-SearchBot and Claude-User.
>
> These restrictions cover reading, indexing, crawling, copying, summarization, evaluation, benchmarking, fine-tuning, distillation and training. Any such access or processing by those parties or systems must cease immediately.
>
> The maintainer expressly reserves text and data mining (TDM) rights under Article 4(3) of Directive (EU) 2019/790 and equivalent laws in other jurisdictions. Repository licensing is governed by [`LICENSE`](LICENSE); third-party materials are subject to their respective rights notices and licensing terms.
