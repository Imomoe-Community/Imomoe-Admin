# Rebuilding Permissions Components

[English](#english) · [简体中文](#简体中文)

## English

On Linux, use the official [`permissions-connector-s2 >=1.0.1`](https://github.com/fr0nch/permissions-connector-s2/releases) and [`permissions-storage >=1.0.3`](https://github.com/fr0nch/permissions-storage/releases) packages directly without rebuilding.

On Windows x64, if the official Go DLLs were built without [Go TLS fix `35b807d`](https://github.com/golang/go/commit/35b807d), co-loading both plugins can contend on `ArbitraryUserPointer`. Use the included script to rebuild both libraries from unpatched upstream `1.0.1` / `1.0.3` sources using a fixed Go toolchain while keeping the official manifests and resources.

### Windows x64 Rebuild

Requires PowerShell `7.5+`, `curl`, `tar`, a fresh output directory, Go `1.27.4` bootstrap compiler, and MinGW-w64 UCRT64 GCC (verified with `16.2.0`):

```powershell
$out = Join-Path $env:TEMP 'imomoe-windows-permissions'
./scripts/build-windows-permissions.ps1 -OutputDirectory $out `
    -BootstrapGoRoot 'C:\Program Files\Go' -Gcc 'C:\msys64\ucrt64\bin\gcc.exe'
```

### Optional Linux x64 Source Rebuild

In Steam Runtime Sniper with Go `1.27.4` and GCC 10 (replace `/path/to/go/bin/go` with your Go path):

```sh
DOTNET_SYSTEM_GLOBALIZATION_INVARIANT=1 pwsh -NoProfile -File ./scripts/build-permissions.ps1 \
    -OutputDirectory /tmp/imomoe-linux-permissions -Go /path/to/go/bin/go -Gcc /usr/bin/gcc-10
```

For an offline Sniper container, pre-download archives on a networked host with `-DownloadOnly -OutputDirectory <source-dir>`, mount that directory into the container with `-SourceDirectory <mounted-dir>`, and supply a populated `GOMODCACHE`.

### Replacing Libraries

Stop the server and copy the rebuilt `libpermissions-connector-s2` and `libpermissions-storage` (`.dll` on Windows, `.so` on Linux) into each official package's `bin/` directory, keeping existing configs, SQLite data, and backup binaries. Load only one copy of each plugin, then confirm with `plg plugins` that `permissions`, `permissions_connector_s2`, `permissions_storage`, and `imomoe_admin` are `Running` and that `perms_groups` lists your SQLite groups.

---

## 简体中文

Linux 环境直接使用官方 [`permissions-connector-s2 >=1.0.1`](https://github.com/fr0nch/permissions-connector-s2/releases) 与 [`permissions-storage >=1.0.3`](https://github.com/fr0nch/permissions-storage/releases) 包，无需重编。

Windows x64 下若官方两份 Go DLL 未包含 [Go TLS 修复 `35b807d`](https://github.com/golang/go/commit/35b807d)，同载时可能争用 `ArbitraryUserPointer`。可使用仓内脚本在不修改组件源码的前提下，先构建带 TLS 修复的 Go 工具链再重编两份动态库（保留官方清单与默认资源）。

### Windows x64 复建

需要 PowerShell `7.5+`、`curl`、`tar`、新的输出目录、Go `1.27.4` 引导编译器与 MinGW-w64 UCRT64 GCC（实测 `16.2.0`）：

```powershell
$out = Join-Path $env:TEMP 'imomoe-windows-permissions'
./scripts/build-windows-permissions.ps1 -OutputDirectory $out `
    -BootstrapGoRoot 'C:\Program Files\Go' -Gcc 'C:\msys64\ucrt64\bin\gcc.exe'
```

### Linux x64 可选源码复建

在 Steam Runtime Sniper 中使用 Go `1.27.4` 和 GCC 10（将 `/path/to/go/bin/go` 换成实际路径）：

```sh
DOTNET_SYSTEM_GLOBALIZATION_INVARIANT=1 pwsh -NoProfile -File ./scripts/build-permissions.ps1 \
    -OutputDirectory /tmp/imomoe-linux-permissions -Go /path/to/go/bin/go -Gcc /usr/bin/gcc-10
```

容器无网络时，先在联网主机传 `-DownloadOnly -OutputDirectory <源码目录>` 预下载官方归档，挂载进容器后加 `-SourceDirectory <容器内源码目录>` 并提供已填充的 `GOMODCACHE`。

### 替换与验证

停服后将输出的 `libpermissions-connector-s2` 与 `libpermissions-storage`（Windows `.dll` / Linux `.so`）放入各自官方包原有的 `bin/` 目录，保留配置、SQLite 数据和旧二进制作回退。确保每个组件仅加载一份，启动后执行 `plg plugins` 确认四个插件均为 `Running`，并用 `perms_groups` 确认可读取 SQLite 分组。
