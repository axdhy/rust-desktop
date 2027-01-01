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


class RuntimeDependencies(unittest.TestCase):
    def setUp(self):
        import runpy
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.cache = self.root / "cache"
        self.cache.mkdir()
        self.out = self.root / "runtime"
        self.api = runpy.run_path(str(Path(__file__).parent / "crates/desktop-updater/runtime_deps.py"))
        self.item = dict(name="a", version="1.0", url="https://example.org/a",
                         format="file", target="bin/a", sha256=self.seed(b"first"))

    def seed(self, content):
        import hashlib
        sha = hashlib.sha256(content).hexdigest()
        (self.cache / sha).write_bytes(content)
        return sha

    def deploy(self, *items, **options):
        return self.api["prepare"](dict(schema=1, packages=list(items)), self.out,
                                   self.cache, offline=True, **options)

    def test_groups_check_and_repair(self):
        extra = dict(self.item, name="b", target="b", group="extra", sha256=self.seed(b"second"))
        self.deploy(self.item, extra)
        self.assertFalse((self.out / "b").exists())
        (self.out / "bin/a").write_bytes(b"bad")
        with self.assertRaises(RuntimeError):
            self.deploy(self.item, check=True)
        self.deploy(self.item)
        self.deploy(self.item, check=True)
        self.deploy(extra, groups=["extra"])
        self.assertEqual((self.out / "b").read_bytes(), b"second")

    def test_archive_and_unsafe_paths(self):
        import io
        import zipfile
        data = io.BytesIO()
        with zipfile.ZipFile(data, "w") as z:
            z.writestr("a", "ok")
            z.writestr("../escape", "bad")
        item = dict(self.item, format="zip", target="z", sha256=self.seed(data.getvalue()))
        with self.assertRaises(ValueError):
            self.deploy(item)
        self.deploy(dict(item, files={"a": "b"}))
        self.assertEqual((self.out / "z/b").read_bytes(), b"ok")

    def test_swap_failure_and_bad_cache(self):
        self.deploy(self.item)
        new = dict(self.item, version="2", sha256=self.seed(b"next"))
        rename = Path.rename

        def fail_stage(path, dest):
            if path.name == "stage":
                raise PermissionError()
            return rename(path, dest)

        with patch.object(Path, "rename", fail_stage), self.assertRaises(PermissionError):
            self.deploy(new)
        (self.cache / new["sha256"]).write_bytes(b"bad")
        with self.assertRaises(RuntimeError):
            self.deploy(new)
        self.deploy(self.item, check=True)

    def test_receipt_stores_only_digests(self):
        item = dict(self.item, url=self.item["url"] + "?token=synthetic")
        manifest = dict(schema=1, packages=[item], overlays={"bin/a": "sample text"})
        prepare = self.api["prepare"]
        prepare(manifest, self.out, self.cache, offline=True)
        receipt = self.out / self.api["RECEIPT"]
        raw = receipt.read_text(encoding="utf8")
        self.assertEqual(set(json.loads(raw)), {"manifest_sha256", "files"})
        self.assertNotIn("synthetic", raw)
        self.assertNotIn("sample text", raw)
        prepare(manifest, self.out, self.cache, check=True)
        manifest["overlays"]["bin/a"] = "changed"
        with self.assertRaises(RuntimeError):
            prepare(manifest, self.out, self.cache, check=True)

    def test_redirect_checks_every_hop(self):
        from urllib.request import Request
        redirect = self.api["HTTPSRedirectHandler"]().redirect_request
        first = Request(self.item["url"])
        second = redirect(first, None, 302, "", {}, "https://example.org/b")
        self.assertEqual(second.full_url, "https://example.org/b")
        for url in ("http://example.org/c", "https://user@example.org/c"):
            with self.subTest(url=url), self.assertRaises(ValueError):
                redirect(second, None, 302, "", {}, url)

    def test_mirror(self):
        import io
        from unittest.mock import Mock
        response = io.BytesIO(b"first")
        response.geturl = lambda: "https://example.org/b"
        opener = Mock()
        opener.open.side_effect = [OSError(), response]
        fetch = self.api["fetch"]
        builder = Mock(return_value=opener)
        with patch.dict(fetch.__globals__, build_opener=builder):
            blob = fetch(dict(self.item, mirrors=[response.geturl()]), self.root / "other")
        self.assertIsInstance(builder.call_args.args[0], self.api["HTTPSRedirectHandler"])
        self.assertEqual(blob.read_bytes(), b"first")
        self.assertEqual(opener.open.call_count, 2)
