"""Project-owned runtime manifests. Standard library only, Python 3.11+."""
import argparse
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path, PureWindowsPath
import re
import shutil
import tempfile
from urllib.parse import urlsplit
from urllib.request import HTTPRedirectHandler, build_opener
from zipfile import ZipFile

RECEIPT = ".runtime-files.json"
LIMIT = 2 * 1024 ** 3


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def relative(name):
    parts = name.split("/")
    if any(not part or part.endswith((" ", ".")) or PureWindowsPath(part).is_reserved()
           or re.search(r'[\x00-\x1f<>:"\\|?*]', part) for part in parts):
        raise ValueError(f"unsafe relative path: {name!r}")
    return Path(*parts)


def select(manifest, groups=()):
    if manifest.get("schema") != 1:
        raise ValueError("expected runtime schema 1")
    result = []
    names = set()
    wanted = set(groups or ["default"])
    for item in manifest["packages"]:
        name = item["name"]
        if not re.fullmatch(r"[a-zA-Z0-9_.-]+", name) or name.lower() in names:
            raise ValueError(f"duplicate or invalid name: {name}")
        names.add(name.lower())
        if not isinstance(item["version"], str) or not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_.+-]*", item["version"]) or item["version"].lower() in {"latest", "stable", "nightly"}:
            raise ValueError(f"{name}: missing version")
        if not re.fullmatch("[0-9a-f]{64}", item["sha256"]):
            raise ValueError(f"{name}: invalid sha256")
        for url in [item["url"], *item.get("mirrors", [])]:
            parsed = urlsplit(url)
            if parsed.scheme != "https" or not parsed.hostname or parsed.username is not None:
                raise ValueError(f"{name}: expected HTTPS URL without credentials")
        relative(item["target"])
        if item["format"] not in ("zip", "file"):
            raise ValueError(f"{name}: unsupported format")
        if "files" in item:
            if item["format"] != "zip" or not item["files"]:
                raise ValueError(f"{name}: invalid file mapping")
            for src, dest in item["files"].items():
                relative(src)
                relative(dest)
        if item.get("group", "default") in wanted:
            result.append(item)
    missing = wanted - {item.get("group", "default") for item in result}
    if missing:
        raise ValueError(f"unknown groups: {sorted(missing)}")
    return result


class HTTPSRedirectHandler(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        parsed = urlsplit(newurl)
        if parsed.scheme != "https" or not parsed.hostname or parsed.username is not None:
            raise ValueError("insecure redirect")
        return super().redirect_request(req, fp, code, msg, headers, newurl)


def fetch(item, cache, offline=False):
    expected = item["sha256"]
    path = cache / expected
    if path.is_file() and digest(path) == expected:
        return path
    label = item["name"] + " " + item["version"]
    if offline:
        raise RuntimeError(f"{label}: missing or invalid offline cache")
    cache.mkdir(parents=True, exist_ok=True)
    opener = build_opener(HTTPSRedirectHandler())
    for url in [item["url"], *item.get("mirrors", [])]:
        try:
            with tempfile.TemporaryDirectory(dir=cache) as temp:
                tmp = Path(temp) / "download"
                with opener.open(url, timeout=90) as stream, tmp.open("wb") as out:
                    if urlsplit(stream.geturl()).scheme != "https":
                        raise ValueError("insecure redirect")
                    while block := stream.read(1024 * 1024):
                        if out.tell() + len(block) > LIMIT:
                            raise ValueError("download too large")
                        out.write(block)
                if digest(tmp) != expected:
                    raise ValueError("SHA-256 mismatch")
                if not path.is_file() or digest(path) != expected:
                    tmp.replace(path)
                return path
        except (OSError, ValueError) as exc:
            reason = exc
    raise RuntimeError(f"{label}: download failed ({reason})") from reason


def manifest_digest(packages, overlays):
    data = json.dumps([packages, overlays], sort_keys=True, separators=(",", ":"))
    return hashlib.sha256(data.encode("utf8")).hexdigest()


def verify(root, packages, overlays):
    try:
        index = json.loads((root / RECEIPT).read_text(encoding="utf8"))
        if index["manifest_sha256"] != manifest_digest(packages, overlays) or not index["files"]:
            return False
        actual = {p.relative_to(root).as_posix() for p in root.rglob("*")
                  if p.is_file() and p != root / RECEIPT}
        return actual == set(index["files"]) and all(
            digest(root / relative(name)) == sha for name, sha in index["files"].items())
    except (OSError, KeyError, TypeError, ValueError, AttributeError):
        return False


def extract(packages, root, cache, offline, overlays):
    outputs = {}
    used = {RECEIPT}
    size = 0

    def write(source, dest, length):
        nonlocal size
        size += length
        key = dest.as_posix()
        if size > LIMIT or key.casefold() in used:
            raise ValueError(f"size limit or duplicate destination: {key}")
        used.add(key.casefold())
        path = root / dest
        path.parent.mkdir(exist_ok=True, parents=True)
        with path.open("xb") as out:
            shutil.copyfileobj(source, out)
        outputs[key] = digest(path)

    for item in packages:
        blob = fetch(item, cache, offline)
        target = relative(item["target"])
        if item["format"] == "file":
            with blob.open("rb") as stream:
                write(stream, target, blob.stat().st_size)
            continue
        with ZipFile(blob) as archive:
            mapping = item.get("files")
            if mapping is None:
                members = [(entry, entry.filename) for entry in archive.infolist() if not entry.is_dir()]
            else:
                members = [(archive.getinfo(src), dst) for src, dst in mapping.items()]
            if not members:
                raise ValueError(f"{item['name']}: empty archive")
            for entry, name in members:
                with archive.open(entry) as stream:
                    write(stream, target / relative(name), entry.file_size)
    for name, content in overlays.items():
        dest = root / relative(name)
        if name not in outputs or not isinstance(content, str):
            raise ValueError(f"expected existing text file: {name}")
        dest.write_text(content, encoding="utf8", newline="\n")
        outputs[name] = digest(dest)
    receipt = dict(manifest_sha256=manifest_digest(packages, overlays), files=outputs)
    (root / RECEIPT).write_text(json.dumps(receipt), encoding="utf8")


@contextmanager
def exclusive(output):
    # A process crash releases the lock. Keep the lock file so two owners cannot
    # race by unlinking an inode that another process has already opened.
    with output.with_name("." + output.name + ".lock").open("a+b") as handle:
        if os.name == "nt":
            import msvcrt
            handle.seek(0)
            msvcrt.locking(handle.fileno(), msvcrt.LK_NBLCK, 1)
        else:
            import fcntl
            fcntl.flock(handle, fcntl.LOCK_EX | fcntl.LOCK_NB)
        yield


def prepare(manifest, output, cache, *, groups=(), offline=False, check=False):
    """Manage only a dedicated output directory. No arbitrary install hooks."""
    packages = select(manifest, groups)
    output = Path(output).absolute()
    cache = Path(cache).resolve()
    overlays = manifest.get("overlays", {})
    if not isinstance(overlays, dict):
        raise ValueError("expected an overlay mapping")
    if output.is_symlink() or getattr(output, "is_junction", lambda: False)() or output.resolve() == output.parent.resolve() or cache.is_relative_to(output.resolve()) or output.resolve().is_relative_to(cache):
        raise ValueError("expected a dedicated runtime directory outside the cache")
    if check:
        if not verify(output, packages, overlays):
            raise RuntimeError("runtime missing, changed or damaged")
        return output
    output.parent.mkdir(parents=True, exist_ok=True)
    with exclusive(output):
        return install(packages, output, cache, offline, overlays)


def install(packages, output, cache, offline, overlays):
    if verify(output, packages, overlays):
        return output
    old = output.with_name(output.name + ".previous")
    if old.exists():
        raise RuntimeError(f"previous installation requires attention: {old}")
    if output.exists() and (not output.is_dir() or (not (output / RECEIPT).is_file() and any(output.iterdir()))):
        raise ValueError("refusing to replace an unmanaged directory")
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent, prefix=".runtime-") as temp:
        stage = Path(temp) / "stage"
        stage.mkdir()
        extract(packages, stage, cache, offline, overlays)
        if not verify(stage, packages, overlays):
            raise RuntimeError("staging verification failed")
        if output.exists():
            output.rename(old)
        try:
            stage.rename(output)
        except OSError:
            if old.exists() and not output.exists():
                old.rename(output)
            raise
        if old.exists():
            shutil.rmtree(old)
    return output


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("manifest", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--cache", type=Path, required=True)
    parser.add_argument("--group", action="append")
    parser.add_argument("--offline", action="store_true")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    prepare(json.loads(args.manifest.read_text(encoding="utf-8-sig")), args.output, args.cache,
            groups=args.group, offline=args.offline, check=args.check)
