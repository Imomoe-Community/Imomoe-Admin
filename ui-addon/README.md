# Admin mouse-menu addon

The two Panorama resources render the NativeBase `custom_hud` menu for `!admin` using the shared `Tactical Smoked Glass` visual style. You can restyle them without rebuilding either plugin. Keep the panel IDs, dialog-variable names, and the `hidden`, `disabled`, `selected`, `spacer`, `passive`, and `checked` classes: NativeBase uses them to render each page and route clicks.

## Build and mount

1. Install **Counter-Strike 2 Workshop Tools** and create an addon named `imomoe_ui` in the Workshop Tools launcher. Copy the `content/csgo_addons/imomoe_ui/panorama/` tree from this directory into that addon's content directory.
2. Run the following in PowerShell with `$cs2` set to your CS2 installation root (the folder containing `game` and `content`):

   ```powershell
   $compiler = Join-Path $cs2 'game/bin/win64/resourcecompiler.exe'
   $source = Join-Path $cs2 'content/csgo_addons/imomoe_ui/panorama'
   Push-Location (Split-Path $compiler)
   try {
       & $compiler -i (Join-Path $source 'styles/custom_game/imomoe_ui/menu.css')
       if ($LASTEXITCODE -ne 0) { throw 'Menu styles failed to compile' }
       & $compiler -i (Join-Path $source 'layout/custom_game/imomoe_ui/menu.xml')
       if ($LASTEXITCODE -ne 0) { throw 'Menu layout failed to compile' }
   } finally {
       Pop-Location
   }
   ```

3. Mount the addon for the server and participating clients. The compiled resources are under `game/csgo_addons/imomoe_ui/panorama/`; keep those relative paths if installing loose files for local tests. The dynamic layout name is `panorama/layout/custom_game/imomoe_ui/menu.vxml_c`.
4. Install NativeBase 0.7.0 or later (0.7.2 recommended for dedicated `#Back` / `BackText` (`back`), `info-view` / `pos-center` root classes, and provider-driven countdowns) on the server and enter `!admin` in game. The footer checkbox uses `FooterToggle` and `FooterToggleText` (`footer_toggle`); the shared passive layout uses `PassiveHint` (`passive_hint`).

For a public Workshop addon, use the CS2 Workshop Tools to package and upload your copy. The plugin package does not include Workshop resources.
