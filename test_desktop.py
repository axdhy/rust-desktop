# 仅测试本地版本与文件处理逻辑。无需测试或模拟 Git 身份、建仓、提交、
# 快照读取及依赖 Git 的构建和冻结流程。

import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import desktop


class Migration(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.crate = self.root / "vendor/rust-desktop"
        self.crate.mkdir(parents=True)
        manifest = '[package]\nname="demo"\nversion="2.5.9"\n[dependencies]\nrust-desktop={path="vendor/rust-desktop"}\n'
        (self.root/"Cargo.toml").write_text(manifest)
        (self.root/"tauri.conf.json").write_text('{"productName":"Demo","version":"2.5.9"}')
        self.old = b'[package]\nname="rust-desktop"\nversion = "0.3.0"\n'
        self.path = self.crate/"Cargo.toml"
        self.path.write_bytes(self.old)
        key = "Cargo.toml"
        self.base = {key:self.old}
        self.new = ("abc","1.0.0",{key:self.old.replace(b"0.3.0", b"1.0.0"),"src/lib.rs":b"// facade"})

    def plan(self):
        return desktop.plan(self.root,self.new,self.base,allow_major=True)

    def test_major_needs_approval(self):
        with self.assertRaisesRegex(ValueError, "major upgrade"):
            desktop.plan(self.root, self.new, self.base)
        self.assertEqual(self.path.read_bytes(), self.old)
        self.assertTrue(self.plan())

    def test_patch_and_minor_are_automatic(self):
        for target in ("0.3.1", "0.4.0"):
            release = ("abc", target, {"Cargo.toml":self.old.replace(b"0.3.0",target.encode()),
                                       "src/lib.rs":b"// facade"})
            self.assertTrue(desktop.plan(self.root, release, self.base))

    def test_sync_once(self):
        with patch("desktop.subprocess.run"):
            desktop.apply(self.root,self.plan())
        data=json.loads((self.root/"desktop-version.json").read_bytes())
        self.assertEqual((data["version"],data["runtimeVersion"]),("2.5.10","1.0.0"))
        self.assertEqual(set(data), {"name", "version", "runtimeVersion"})
        self.assertEqual((self.crate/"REVISION").read_text().strip(), "abc")
        self.assertEqual(self.plan(),{})

    def test_local_changes(self):
        self.path.write_bytes(self.old+b"# local edits")
        with self.assertRaises(ValueError):
            self.plan()

    def test_downgrade(self):
        self.path.write_bytes(self.old.replace(b"0.3.0",b"2.0.0"))
        with self.assertRaises(ValueError):
            self.plan()

    def test_failure_restores_files(self):
        with patch("desktop.subprocess.run",side_effect=OSError("cargo unavailable")):
            with self.assertRaises(OSError):
                desktop.apply(self.root,self.plan())
        self.assertEqual(self.path.read_bytes(), self.old)
        self.assertFalse((self.root/"desktop-version.json").exists())
        self.assertTrue(self.plan())

    def test_version_drift(self):
        (self.root/"tauri.conf.json").write_text('{"version":"1.2.3"}')
        with self.assertRaises(ValueError):
            self.plan()

    def test_same_version_source_change(self):
        self.path.write_bytes(self.old.replace(b"0.3.0",b"1.0.0")+b"# drift")
        with self.assertRaises(ValueError):
            self.plan()

    def test_rejects_direct_internal_dependencies(self):
        manifest = self.root / "Cargo.toml"
        with manifest.open("a") as out:
            out.write('desktop-core={path="crates/desktop-core"}\n')
        with self.assertRaisesRegex(ValueError, "only rust-desktop"):
            self.plan()

    def test_first_install_needs_no_module_selection(self):
        self.path.unlink()
        self.crate.rmdir()
        with patch("desktop.subprocess.run"):
            desktop.apply(self.root, self.plan())
        self.assertEqual(self.plan(), {})
        self.assertTrue((self.crate / "src/lib.rs").is_file())
