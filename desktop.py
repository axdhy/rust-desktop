"""Single-client snapshot synchronization. Requires Python 3.11+, Git and Cargo."""
import argparse
import io
import os
import contextlib
import functools
import json
import re
import subprocess
import sys
import tarfile
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent
MODULES = ("desktop-core", "desktop-runtime", "desktop-updater")
VERSION = re.compile(r"(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)", re.ASCII)


def version(s):
    if not isinstance(s, str) or not VERSION.fullmatch(s):
        raise ValueError(f"expected stable X.Y.Z version, got {s!r}")
    return tuple(map(int, s.split(".")))


def require(condition, message):
    if not condition:
        raise ValueError(message)


def git(*args, cwd=ROOT):
    return subprocess.check_output(["git", *args], cwd=cwd)


def snapshot(ref, source=ROOT):
    rev = git("rev-parse", "--verify", "--end-of-options", ref + "^{commit}", cwd=source).decode().strip()
    return committed(rev, source)


@functools.lru_cache(maxsize=8)
def committed(rev, source):
    def git(*args):
        return subprocess.check_output(["git", *args], cwd=source)
    paths = ["Cargo.toml", "crates"]
    if git("ls-tree", "--name-only", rev, "--", "LICENSE").strip():
        paths.append("LICENSE")
    if git("ls-tree", "--name-only", rev, "--", "src").strip():
        paths.append("src")
    if git("ls-tree", "--name-only", rev, "--", "build.rs").strip():
        paths.append("build.rs")
        if not git("ls-tree", "--name-only", rev, "--", "crates/desktop-updater/prepare.ps1").strip():
            paths.append("desktop.py")
    data = git("archive", "--format=tar", rev, "--", *paths)
    files = {}
    with tarfile.open(fileobj=io.BytesIO(data)) as tar:
        for item in tar:
            if item.isfile():
                files[item.name] = tar.extractfile(item).read().replace(b"\r\n", b"\n")
    root = files.pop("Cargo.toml")
    ver = tomllib.loads(root.decode())["workspace"].get("package", {}).get("version")
    if "src/lib.rs" in files:
        # Vendored manifests must not declare a second Cargo workspace.
        files["Cargo.toml"] = root[root.index(b"[package]"):].replace(
            b"version.workspace = true", f'version = "{ver}"'.encode())
        package = tomllib.loads(files["Cargo.toml"].decode())["package"]
        require(package["name"] == "rust-desktop" and package["version"] == ver, "bad facade")
    if ver:
        version(ver)
        for name in MODULES:
            key = f"crates/{name}/Cargo.toml"
            files[key] = files[key].replace(b"version.workspace = true", f'version = "{ver}"'.encode())
            require(tomllib.loads(files[key].decode())["package"]["version"] == ver,
                    f"{name}: release version mismatch")
    return rev, ver, files


def read(path):
    return path.read_bytes().replace(b"\r\n", b"\n") if path.exists() else None


def package_version(raw, new):
    text = raw.decode()
    section = re.search(r"(?ms)^\[package\].*?(?=^\[|\Z)", text)
    require(section, "missing package section")
    updated, count = re.subn(r'(?m)^(version\s*=\s*")[^"]+"', rf'\g<1>{new}"', section[0])
    require(count == 1, "expected one explicit package version")
    return (text[:section.start()] + updated + text[section.end():]).encode()


def plan(client, release, baseline=None, source=ROOT, *, allow_major=False):
    rev, target, sources = release
    require(target, "select a release with a unified workspace version")
    manifest, conf, record = (client / f for f in ("Cargo.toml", "tauri.conf.json", "desktop-version.json"))
    cargo = tomllib.loads(manifest.read_text(encoding="utf8"))
    app = json.loads(conf.read_bytes())
    current = cargo["package"]["version"]
    major, minor, patch = version(current)
    require(app["version"] == current, f"{client}: Cargo/Tauri versions disagree")
    meta = json.loads(record.read_bytes()) if record.exists() else None
    deps = cargo["dependencies"]
    require("rust-desktop" in deps and not set(MODULES).intersection(deps),
            "declare only rust-desktop as the desktop library dependency")
    require("src/lib.rs" in sources and "Cargo.toml" in sources, "revision predates the facade")
    root = (client / deps["rust-desktop"]["path"]).resolve()
    require(root == client.resolve() / "vendor" / "rust-desktop", "unsafe vendor path")
    marker = root / "REVISION"
    revision = marker.read_text().strip() if marker.exists() else None
    if meta:
        revision = revision or meta.get("revision")
        require(version(current) >= version(meta["version"]), "client version moved backwards")
    previous = baseline or {}
    manifest_path = root / "Cargo.toml"
    old = meta["runtimeVersion"] if meta else target
    if manifest_path.exists():
        pkg = tomllib.loads(manifest_path.read_text(encoding="utf8"))["package"]
        require(pkg["name"] == "rust-desktop", "unexpected vendor package")
        require(not meta or pkg["version"] == old, "snapshot and tracking record disagree")
        old = pkg["version"]
    require(version(target) >= version(old), f"refusing downgrade {old} -> {target}")
    require(allow_major or version(target)[0] == version(old)[0],
            f"major upgrade {old} -> {target} requires review; use -AllowMajor or --allow-major, "
            "or build the committed snapshot with -Frozen")
    bump = version(target) > version(old)
    new = f"{major}.{minor}.{patch+1}" if bump else current
    changes = {}
    if revision and bump:
        _, previous_version, previous = snapshot(revision, source)
        require(previous_version == old, "revision and recorded version disagree")
    if not bump:
        previous = sources
    existing = {p.relative_to(root).as_posix() for p in root.rglob("*")
                if p.is_file() and (p.suffix == ".rs" or p.name == "Cargo.toml")
                and "target" not in p.relative_to(root).parts}
    for file in existing | sources.keys() | previous.keys():
        path = root / file
        require(path.resolve().is_relative_to(root), f"unsafe file: {path}")
        actual = read(path)
        if actual == sources.get(file):
            continue
        if not bump and (meta or manifest_path.exists()) and (file.endswith((".rs", ".py")) or file.endswith("Cargo.toml")):
            raise ValueError(f"{path}: source changed without a runtime version bump")
        require(actual is None or actual == previous.get(file),
                f"{path}: local edits or unknown base, inspect before syncing")
        changes[path] = sources.get(file)
    if bump:
        changes[manifest] = package_version(manifest.read_bytes(), new)
        pattern = rb'("version"\s*:\s*")' + re.escape(current.encode()) + rb'"'
        data, count = re.subn(pattern, lambda m: m[1] + new.encode() + b'"', conf.read_bytes())
        require(count == 1 and json.loads(data)["version"] == new, "ambiguous tauri version")
        changes[conf] = data
    tracking = dict(name=app["productName"], version=new, runtimeVersion=target)
    if tracking != meta:
        changes[record] = (json.dumps(tracking, ensure_ascii=False, indent=2) + "\n").encode()
    if not marker.exists() or bump:
        changes[marker] = (rev + "\n").encode()
    print(f"{app['productName']}: client {current} -> {new}, runtime {old} -> {target}, "
          f"{'sync required' if changes else 'current'}")
    return changes


def apply(client, changes):
    if not changes:
        return
    original = {p: p.read_bytes() if p.exists() else None for p in [*changes, client / "Cargo.lock"]}
    try:
        for path, data in changes.items():
            if data is None:
                path.unlink()
            else:
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(data)
        subprocess.run(["cargo", "tree", "--depth", "0",
                        "--config", 'resolver.incompatible-rust-versions="fallback"'], cwd=client,
                       check=True, stdout=subprocess.DEVNULL)
    except BaseException:
        for path, data in original.items():
            if data is None:
                path.unlink(missing_ok=True)
            else:
                path.write_bytes(data)
        raise


@contextlib.contextmanager
def exclusive(client):
    require((client / "Cargo.toml").is_file(), f"missing client: {client}")
    path = client / "target/desktop-update.lock"
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a+b") as lock:
        lock.seek(0)
        if os.name == "nt":
            import msvcrt
            msvcrt.locking(lock.fileno(), msvcrt.LK_NBLCK, 1)
        else:
            import fcntl
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        yield


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["sync", "status"])
    parser.add_argument("client", help="client directory")
    parser.add_argument("--base", help="known baseline for untracked snapshots")
    parser.add_argument("--allow-major", action="store_true")
    args = parser.parse_args()
    require(not args.allow_major or args.action == "sync", "--allow-major requires sync")
    client = Path(args.client).resolve()
    with exclusive(client):
        baseline = snapshot(args.base)[2] if args.base else None
        changes = plan(client, snapshot("HEAD"), baseline, allow_major=args.allow_major or args.action == "status")
        if args.action == "status":
            return int(bool(changes))
        first_sync = not (client / "desktop-version.json").exists()
        apply(client, changes)
        if first_sync:
            checklist = ROOT / "crates/desktop-runtime/options.md"
            print(checklist.read_text(encoding="utf8"))
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, KeyError, ValueError, subprocess.SubprocessError) as error:
        print(f"desktop: {error}", file=sys.stderr)
        sys.exit(2)
