"""Read a Bough migration snapshot. Restore bytes into a new private sandbox only.
No VM, service, commands from archives, network or live-volume access.
"""
import hashlib
import json
from pathlib import Path, PurePosixPath
import shutil
import sqlite3
import sys
import tarfile
import tempfile

REQUIRED = {"pg.tar", "redis.tar", "minio.tar", "mail.tar", "inbox.db",
            "cluster-before.sql", "inspect.json", "images.tar"}


def require(ok, reason):
    if not ok:
        raise ValueError(reason)


def relative(raw):
    path = PurePosixPath(raw)
    require(path.parts and not path.is_absolute() and ".." not in path.parts,
            "invalid snapshot path")
    return str(path)


def manifest(path):
    entries = {}
    for line in path.read_text().splitlines():
        checksum, name = line.split("  ", 1)
        name = relative(name)
        require(name not in entries, "duplicate manifest entry")
        entries[name] = checksum
    return entries


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as source:
        for block in iter(lambda: source.read(1024 * 1024), b""):
            h.update(block)
    return h.hexdigest()


def restore_files(archive, target):
    target.mkdir(mode=0o700)
    with tarfile.open(archive, "r:") as tar:
        for entry in tar:
            if entry.isdir() and entry.name in (".", "./"):
                continue
            path = target / relative(entry.name)
            if entry.isdir():
                path.mkdir(parents=True, exist_ok=True)
                continue
            require(entry.isfile(), "unexpected link or special file")
            path.parent.mkdir(parents=True, exist_ok=True)
            with tar.extractfile(entry) as src, path.open("xb") as dst:
                shutil.copyfileobj(src, dst)


def verify(source):
    entries = manifest(source / "SHA256SUMS")
    require(set(entries) == REQUIRED, "incomplete snapshot manifest")
    for name, checksum in entries.items():
        require(not (source/name).is_symlink() and digest(source/name) == checksum,
                "snapshot checksum mismatch")
    result = {"checkedArtifacts": len(entries), "migrationReady": False}
    with tempfile.TemporaryDirectory(prefix="bough-restore-") as temp:
        root = Path(temp)
        for name in ("pg", "redis", "minio", "mail"):
            folder = root / name
            restore_files(source / (name + ".tar"), folder)
            if name == "mail":
                shutil.copyfile(source / "inbox.db", folder / "inbox.db")
                db = sqlite3.connect((folder / "inbox.db").as_uri() + "?mode=ro&immutable=1", uri=True)
                try:
                    require(db.execute("pragma integrity_check").fetchall() == [("ok",)],
                            "SQLite integrity check failed")
                finally:
                    db.close()
            expected = manifest(source / (name + ".sha"))
            if name != "mail":
                actual = {str(p.relative_to(folder)) for p in folder.rglob("*") if p.is_file()}
                require(actual == set(expected), "file list mismatch for " + name)
            for path, checksum in expected.items():
                require(digest(folder / path) == checksum, "restored file mismatch for " + name)
            result[name] = len(expected)
        result["pgMajor"] = (root / "pg/PG_VERSION").read_text().strip()
        result["sqliteIntegrity"] = "ok"
    return result


if __name__ == "__main__":
    print(json.dumps(verify(Path(sys.argv[1]))))
