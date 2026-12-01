#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Package Admin and optionally verify explicitly selected dependency ZIPs."""

import argparse
import json
import re
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

from provider_abi import check_abi


ROOT = Path(__file__).resolve().parents[1]
PLUGIFY = "game/csgo/addons/plugify"


def verify_dependencies(folder, platform, nativebase_package_version=None):
    sdk = json.loads((ROOT / "runtime/s2sdk.json").read_bytes())
    nativebase = json.loads((ROOT / "runtime/nativebase.json").read_bytes())
    envs = f"{PLUGIFY}/envs"
    nativebase_version = nativebase_package_version or nativebase["version"]
    version_pattern = r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)"
    if not re.fullmatch(version_pattern, nativebase_version):
        raise ValueError(f"Invalid NativeBase package version: {nativebase_version!r}")
    admin = json.loads((ROOT / "imomoe_admin.pplugin").read_bytes())
    require_version_constraint(admin, "s2sdk", sdk["version"])
    require_version_constraint(admin, "imomoe_native_base", nativebase_version)
    for name, version, path, asset in (
        ("s2sdk", sdk["version"], "plugify-plugin-s2sdk/plugify-plugin-s2sdk.pplugin",
         f"s2sdk-fork-{sdk['version']}-{sdk['commit'][:7]}-{platform}.zip"),
        ("imomoe_native_base", nativebase_version, "imomoe_native_base/imomoe_native_base.pplugin",
         f"imomoe-native-base-{nativebase_version}-{platform}.zip"),
    ):
        with ZipFile(folder / asset) as archive:
            loaded = json.loads(archive.read(f"{envs}/{path}"))
            if version != loaded["version"]:
                raise ValueError(f"Expected the selected {name} {version}, got {loaded['version']}")
            if name == "imomoe_native_base":
                require_version_constraint(loaded, "s2sdk", sdk["version"])
                hud = json.loads(
                    (ROOT / "bindings/imomoe_native_base_hud.pplugin").read_bytes()
                )
                if tuple(map(int, version.split("."))) >= tuple(map(int, hud["version"].split("."))):
                    check_abi(loaded, hud)
            check_abi(loaded, json.loads((ROOT / "bindings" / f"{name}.pplugin").read_bytes()))
            if name == "s2sdk" and json.loads(archive.read(f"{envs}/plugify-plugin-s2sdk/s2sdk-fork.json")) != sdk:
                raise ValueError("SDK fork identity mismatch")


def require_version_constraint(manifest, dependency_name, selected_version):
    dependency = next(
        (item for item in manifest.get("dependencies", []) if item["name"] == dependency_name),
        None,
    )
    constraint = dependency.get("constraints", "") if dependency else ""
    match = re.fullmatch(r"(>=|=)?((?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*))", constraint)
    if not match:
        raise ValueError(f"Unsupported {dependency_name} constraint: {constraint or '(unspecified)'}")
    operator, minimum = match.groups()
    candidate = tuple(map(int, selected_version.split(".")))
    required = tuple(map(int, minimum.split(".")))
    compatible = candidate >= required if operator == ">=" else candidate == required
    if not compatible:
        raise ValueError(f"Selected {dependency_name} {selected_version} does not satisfy {constraint}")


def package(archive, binary, platform, dependency_dir=None, nativebase_package_version=None):
    windows = platform == "windows-x64"
    magic = b"MZ" if windows else b"\x7fELF"
    prefix, suffix = ("", ".dll") if windows else ("lib", ".so")
    envs = f"{PLUGIFY}/envs"
    manifest = f"{envs}/imomoe_admin/imomoe_admin.pplugin"
    files = {
        manifest: ROOT / "imomoe_admin.pplugin",
        f"{envs}/imomoe_admin/bin/{prefix}imomoe_admin{suffix}": binary,
        "LICENSE": ROOT / "LICENSE",
    }
    for name in ("admin.jsonc", "announcements.jsonc", "translations/en.jsonc", "translations/zh-CN.jsonc",
                 "schemas/admin.schema.json", "schemas/announcements.schema.json", "schemas/translations.schema.json"):
        files[f"{PLUGIFY}/configs/imomoe_admin/{name}"] = ROOT / "configs/imomoe_admin" / name

    # Validate source material before writing, then verify the actual ZIP entries.
    for name, path in files.items():
        if not path.is_file():
            raise FileNotFoundError(path)
        if "/bin/" in name:
            with path.open("rb") as stream:
                if stream.read(len(magic)) != magic:
                    raise ValueError(f"Binary does not match {platform}: {path}")
    if dependency_dir:
        verify_dependencies(dependency_dir, platform, nativebase_package_version)
    archive.parent.mkdir(parents=True, exist_ok=True)
    with ZipFile(archive, "x", compression=ZIP_DEFLATED) as out:
        for name, path in files.items():
            out.write(path, name)
    with ZipFile(archive) as out:
        if out.read(manifest) != files[manifest].read_bytes():
            raise ValueError("Packaged Admin manifest differs from source")
        if set(out.namelist()) != files.keys() or out.testzip() is not None:
            raise ValueError("Admin ZIP failed inventory or CRC validation")
    print(f"Verified Admin package: {archive}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--platform", choices=("windows-x64", "linux-x64"), required=True)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--dependency-dir", type=Path, help="directory containing the selected shared ZIPs for pairing verification")
    parser.add_argument(
        "--nativebase-package-version",
        help="select a specific NativeBase release asset; defaults to runtime/nativebase.json",
    )
    parser.add_argument("--archive", type=Path, required=True)
    args = parser.parse_args()
    package(
        args.archive, args.binary, args.platform, args.dependency_dir,
        args.nativebase_package_version,
    )
