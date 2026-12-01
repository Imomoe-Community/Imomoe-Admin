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

    def write_dependencies(
        self, nativebase_asset_version, provider_version=None, *, mismatched_method=False,
        sdk_constraint="3.5.2", hud=False,
    ):
        provider_version = provider_version or nativebase_asset_version
        nativebase = json.loads(json.dumps(self.nativebase_consumer))
        nativebase["version"] = provider_version
        next(item for item in nativebase["dependencies"] if item["name"] == "s2sdk")["constraints"] = sdk_constraint
        if mismatched_method:
            nativebase["methods"][0]["retType"]["type"] = "bool"
        if hud:
            manifest = json.loads((ROOT / "bindings/imomoe_native_base_hud.pplugin").read_bytes())
            nativebase["methods"].extend(manifest["methods"])
        native_archive = self.dependencies / (
            f"imomoe-native-base-{nativebase_asset_version}-windows-x64.zip"
        )
        with zipfile.ZipFile(native_archive, "w") as archive:
            path = f"{package.PLUGIFY}/envs/imomoe_native_base/imomoe_native_base.pplugin"
            archive.writestr(path, json.dumps(nativebase))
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

    def test_explicit_0_4_remains_valid_when_default_pin_moves_to_0_5(self):
        self.write_dependencies("0.4.0")
        future_root = self.dependencies / "future-admin"
        for directory in ("runtime", "bindings"):
            (future_root / directory).mkdir(parents=True)
        shutil.copy2(ROOT / "imomoe_admin.pplugin", future_root / "imomoe_admin.pplugin")
        for name in ("imomoe_native_base", "imomoe_native_base_hud", "s2sdk"):
            shutil.copy2(ROOT / "bindings" / f"{name}.pplugin", future_root / "bindings" / f"{name}.pplugin")
        shutil.copy2(ROOT / "runtime/s2sdk.json", future_root / "runtime/s2sdk.json")
        nativebase_default = json.loads((ROOT / "runtime/nativebase.json").read_bytes())
        nativebase_default["version"] = "0.5.0"
        (future_root / "runtime/nativebase.json").write_text(json.dumps(nativebase_default))
        with patch.object(package, "ROOT", future_root):
            package.verify_dependencies(
                self.dependencies, "windows-x64", nativebase_package_version="0.4.0"
            )

    def test_default_selection_keeps_the_reproducible_pin(self):
        self.write_dependencies("0.4.0")
        package.verify_dependencies(self.dependencies, "windows-x64")

    def test_explicit_selection_checks_0_5_provider_version_and_consumed_abi(self):
        self.write_dependencies("0.5.0")
        package.verify_dependencies(
            self.dependencies, "windows-x64", nativebase_package_version="0.5.0"
        )

    def test_hud_abi_is_required_only_in_hud_capable_provider_versions(self):
        self.write_dependencies("0.5.1")
        package.verify_dependencies(self.dependencies, "windows-x64", "0.5.1")
        self.write_dependencies("0.6.0")
        with self.assertRaisesRegex(ValueError, "ABI mismatch: methods RefreshCustomHudMenu"):
            package.verify_dependencies(self.dependencies, "windows-x64", "0.6.0")
        self.write_dependencies("0.6.0", hud=True)
        package.verify_dependencies(self.dependencies, "windows-x64", "0.6.0")

    def test_manifest_version_must_match_the_selected_asset(self):
        self.write_dependencies("0.5.0", provider_version="0.4.0")
        with self.assertRaisesRegex(ValueError, "selected imomoe_native_base 0.5.0"):
            package.verify_dependencies(
                self.dependencies, "windows-x64", nativebase_package_version="0.5.0"
            )

    def test_incompatible_consumed_signature_is_rejected(self):
        self.write_dependencies("0.5.0", mismatched_method=True)
        with self.assertRaisesRegex(ValueError, "ABI mismatch"):
            package.verify_dependencies(
                self.dependencies, "windows-x64", nativebase_package_version="0.5.0"
            )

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
        self.write_dependencies("0.5.0", sdk_constraint="3.4.3")
        with self.assertRaisesRegex(ValueError, "Selected s2sdk 3.5.2 does not satisfy 3.4.3"):
            package.verify_dependencies(
                self.dependencies, "windows-x64", nativebase_package_version="0.5.0"
            )

    def test_admin_sdk_minimum_is_enforced_and_constraint_operators_are_exact(self):
        admin = json.loads((ROOT / "imomoe_admin.pplugin").read_bytes())
        next(item for item in admin["dependencies"] if item["name"] == "s2sdk")["constraints"] = ">=3.6.0"
        with patch.object(package, "ROOT", self._root_with_admin(admin)):
            self.write_dependencies("0.5.0")
            with self.assertRaisesRegex(ValueError, "Selected s2sdk 3.5.2 does not satisfy >=3.6.0"):
                package.verify_dependencies(
                    self.dependencies, "windows-x64", nativebase_package_version="0.5.0"
                )
        admin = json.loads((ROOT / "imomoe_admin.pplugin").read_bytes())
        next(item for item in admin["dependencies"] if item["name"] == "imomoe_native_base")["constraints"] = ">0.4.0"
        with self.assertRaisesRegex(ValueError, "Unsupported imomoe_native_base constraint"):
            package.require_version_constraint(admin, "imomoe_native_base", "0.5.0")

    def _root_with_admin(self, admin):
        root = self.dependencies / "admin-manifest"
        (root / "runtime").mkdir(parents=True, exist_ok=True)
        (root / "bindings").mkdir()
        (root / "imomoe_admin.pplugin").write_text(json.dumps(admin))
        for name in ("imomoe_native_base", "imomoe_native_base_hud", "s2sdk"):
            shutil.copy2(ROOT / "bindings" / f"{name}.pplugin", root / "bindings" / f"{name}.pplugin")
        for name in ("nativebase.json", "s2sdk.json"):
            shutil.copy2(ROOT / "runtime" / name, root / "runtime" / name)
        return root

    def test_below_minimum_and_path_like_versions_are_rejected(self):
        with self.assertRaisesRegex(ValueError, "does not satisfy >=0.4.0"):
            package.verify_dependencies(
                self.dependencies, "windows-x64", nativebase_package_version="0.3.0"
            )
        with self.assertRaisesRegex(ValueError, "Invalid NativeBase package version"):
            package.verify_dependencies(
                self.dependencies, "windows-x64", nativebase_package_version="../0.5.0"
            )


if __name__ == "__main__":
    unittest.main()
