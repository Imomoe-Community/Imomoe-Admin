# SPDX-License-Identifier: AGPL-3.0-or-later
"""Exercise the selected NativeBase release and provider ABI checks."""

import copy
import json
import shutil
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))
import package


class PackageDependencyTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.dependencies = Path(self.directory.name)
        self.sdk = json.loads((ROOT / "runtime/s2sdk.json").read_bytes())
        self.nativebase_consumer = json.loads(
            (ROOT / "bindings/imomoe_native_base.pplugin").read_bytes()
        )
        self.sdk_consumer = json.loads((ROOT / "bindings/s2sdk.pplugin").read_bytes())

    def tearDown(self):
        self.directory.cleanup()

    def write_dependencies(self, nativebase_asset_version, *, provider=None):
        if provider is None:
            provider = {**self.nativebase_consumer, "version": nativebase_asset_version}
        native_archive = self.dependencies / (
            f"imomoe-native-base-{nativebase_asset_version}-windows-x64.zip"
        )
        with zipfile.ZipFile(native_archive, "w") as archive:
            path = f"{package.PLUGIFY}/envs/imomoe_native_base/imomoe_native_base.pplugin"
            archive.writestr(path, json.dumps(provider))
        sdk_archive = self.dependencies / (
            f"s2sdk-fork-{self.sdk['version']}-{self.sdk['commit'][:7]}-windows-x64.zip"
        )
        with zipfile.ZipFile(sdk_archive, "w") as archive:
            path = f"{package.PLUGIFY}/envs/plugify-plugin-s2sdk/plugify-plugin-s2sdk.pplugin"
            archive.writestr(path, json.dumps(self.sdk_consumer))
            archive.writestr(
                f"{package.PLUGIFY}/envs/plugify-plugin-s2sdk/s2sdk-fork.json",
                json.dumps(self.sdk),
            )

    def test_default_selection_pairs_nativebase_0_7_with_the_consumed_abi(self):
        self.write_dependencies("0.7.2")
        package.verify_dependencies(self.dependencies, "windows-x64")

    def test_explicit_selection_accepts_a_newer_abi_compatible_provider(self):
        self.write_dependencies("0.7.3")
        package.verify_dependencies(
            self.dependencies, "windows-x64", nativebase_package_version="0.7.3"
        )

    def test_pairing_rejects_missing_hud_exports(self):
        for name in (
            "HasHudCapture",
            "SetCustomHudMenuToggle",
            "RefreshCustomHudMenu",
            "SetCustomHudMenuSubtitle",
            "SetCustomHudMenuTimeout",
        ):
            with self.subTest(name=name):
                provider = {
                    **self.nativebase_consumer,
                    "methods": [m for m in self.nativebase_consumer["methods"] if m["name"] != name],
                }
                self.write_dependencies("0.7.2", provider=provider)
                with self.assertRaisesRegex(ValueError, f"ABI mismatch: methods {name}"):
                    package.verify_dependencies(self.dependencies, "windows-x64")

    def test_pairing_rejects_wrong_hud_callback_abi(self):
        provider = copy.deepcopy(self.nativebase_consumer)
        callback = next(p for p in provider["prototypes"] if p["name"] == "CustomHudMenuToggleCallback")
        callback["paramTypes"][1]["type"] = "int32"
        self.write_dependencies("0.7.2", provider=provider)
        with self.assertRaisesRegex(ValueError, "ABI mismatch: prototypes CustomHudMenuToggleCallback"):
            package.verify_dependencies(self.dependencies, "windows-x64")

    def test_manifest_version_must_match_the_selected_asset(self):
        self.write_dependencies("0.7.3", provider=self.nativebase_consumer)
        with self.assertRaisesRegex(ValueError, r"selected imomoe_native_base 0\.7\.3, got 0\.7\.2"):
            package.verify_dependencies(
                self.dependencies, "windows-x64", nativebase_package_version="0.7.3"
            )

    def test_incompatible_consumed_signature_is_rejected(self):
        provider = copy.deepcopy(self.nativebase_consumer)
        respawn = next(m for m in provider["methods"] if m["name"] == "ForceRespawnClient")
        respawn["retType"]["type"] = "bool"
        self.write_dependencies("0.7.2", provider=provider)
        with self.assertRaisesRegex(ValueError, "ABI mismatch: methods ForceRespawnClient"):
            package.verify_dependencies(self.dependencies, "windows-x64")

    def test_independent_sdk_abi_accepts_a_newer_snapshot_and_rejects_drift(self):
        binding = self.sdk_consumer
        provider = copy.deepcopy(binding)
        provider["version"] = "3.5.3"
        package.check_abi(provider, binding)
        for group, change in (
            ("methods", lambda item: item.update(funcName="DifferentExport")),
            ("prototypes", lambda item: item.update(retType={"type": "double"})),
            ("enums", lambda item: item["values"][0].update(value=12345)),
        ):
            with self.subTest(group=group):
                mutated = copy.deepcopy(provider)
                change(mutated[group][0])
                with self.assertRaisesRegex(ValueError, f"ABI mismatch: {group}"):
                    package.check_abi(mutated, binding)

    def test_nativebase_sdk_pair_constraint_is_checked_even_when_abi_matches(self):
        provider = copy.deepcopy(self.nativebase_consumer)
        next(item for item in provider["dependencies"] if item["name"] == "s2sdk")["constraints"] = "3.4.3"
        self.write_dependencies("0.7.2", provider=provider)
        with self.assertRaisesRegex(ValueError, "Selected s2sdk 3.5.2 does not satisfy 3.4.3"):
            package.verify_dependencies(self.dependencies, "windows-x64")

    def test_admin_sdk_minimum_is_enforced_and_constraint_operators_are_exact(self):
        admin = json.loads((ROOT / "imomoe_admin.pplugin").read_bytes())
        next(item for item in admin["dependencies"] if item["name"] == "s2sdk")["constraints"] = ">=3.6.0"
        with patch.object(package, "ROOT", self._root_with_admin(admin)):
            self.write_dependencies("0.7.2")
            with self.assertRaisesRegex(ValueError, "Selected s2sdk 3.5.2 does not satisfy >=3.6.0"):
                package.verify_dependencies(self.dependencies, "windows-x64")
        admin = json.loads((ROOT / "imomoe_admin.pplugin").read_bytes())
        next(item for item in admin["dependencies"] if item["name"] == "imomoe_native_base")["constraints"] = ">0.7.0"
        with self.assertRaisesRegex(ValueError, "Unsupported imomoe_native_base constraint"):
            package.require_version_constraint(admin, "imomoe_native_base", "0.7.1")

    def _root_with_admin(self, admin):
        root = self.dependencies / "admin-manifest"
        (root / "runtime").mkdir(parents=True, exist_ok=True)
        (root / "bindings").mkdir()
        (root / "imomoe_admin.pplugin").write_text(json.dumps(admin))
        for name in ("imomoe_native_base", "s2sdk"):
            shutil.copy2(ROOT / "bindings" / f"{name}.pplugin", root / "bindings" / f"{name}.pplugin")
        for name in ("nativebase.json", "s2sdk.json"):
            shutil.copy2(ROOT / "runtime" / name, root / "runtime" / name)
        return root

    def test_below_minimum_and_path_like_versions_are_rejected(self):
        with self.assertRaisesRegex(ValueError, r"Selected imomoe_native_base 0\.6\.1 does not satisfy >=0\.7\.0"):
            package.verify_dependencies(
                self.dependencies, "windows-x64", nativebase_package_version="0.6.1"
            )
        with self.assertRaisesRegex(ValueError, "Invalid NativeBase package version"):
            package.verify_dependencies(
                self.dependencies, "windows-x64", nativebase_package_version="../0.7.0"
            )


if __name__ == "__main__":
    unittest.main()
