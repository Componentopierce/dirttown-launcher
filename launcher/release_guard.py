"""Launcher CI checks the public pins. The publisher additionally checks the local build."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parent
PINS = json.loads((ROOT / "equipment-baseline.json").read_text(encoding="utf8"))


def require(ok, message):
    if not ok:
        raise SystemExit(message)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def check_package(build, name, digest, size):
    path = build / name
    require(path.stat().st_size == size and sha(path.read_bytes()) == digest,
            f"Wrong release package {name}")


def check_local(build, evidence):
    tools = build / "tools" / "src"
    for name, digest in PINS["protected_sources"].items():
        content = (tools / name).read_bytes().replace(b"\r\n", b"\n")
        require(sha(content) == digest, f"Review changes to {name} and rerun equipment checks")
    with zipfile.ZipFile(build / PINS["tools"]["name"]) as archive:
        require(sorted(archive.namelist()) == sorted(PINS["members"]), "Unexpected Tools archive layout")
        for name, digest in PINS["members"].items():
            require(sha(archive.read(name)) == digest, f"Unexpected {name}")
        data = archive.read("Tools.dll")
        require(len(data) == PINS["dll_size"], "Wrong Tools size")
        require(data == (build / "dt_breaker.dll").read_bytes(), "Stale Tools package")
        require(not any(s in data for s in (b"skin audit ", b"garage QA open=", b"driveqa.keys")),
                "Test build in release package")
    require(sha((build / "version.dll").read_bytes()) == PINS["loader"], "Review loader changes")
    for log, markers in PINS["tests"].items():
        text = (evidence / log).read_text(encoding="utf-8-sig")
        for marker in markers:
            require(marker in text and "FAILED" not in text, f"{log} missing successful {marker}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build", type=Path, help="Private build directory for release checks")
    parser.add_argument("--evidence", type=Path, help="Test log directory")
    args = parser.parse_args()
    require(bool(args.build) == bool(args.evidence), "Supply both --build and --evidence")
    version = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["version"]
    require(version == PINS["version"], "Review equipment baseline before bumping the launcher")
    studio = (ROOT / "src/updater/studio.rs").read_text(encoding="utf8")
    setups = (ROOT / "src/machine_setups.rs").read_text(encoding="utf8")
    for group, prefix, title in (("tools", "TOOLS_", "Equipment-Spawner-Tools"), ("art", "", "Machine-Art")):
        entry = PINS[group]
        name, digest, size = entry["name"], entry["sha256"], entry["size"]
        require(name == f"{title}-{version}.zip" and f'const {prefix}ARCHIVE: &str = "{name}";' in studio
                and f'const {prefix}HASH: &str = "{digest}";' in studio
                and f'({prefix}ARCHIVE, "v{version}", {size}, {prefix}HASH)' in studio,
                f"Wrong {group} package or version")
        if args.build:
            check_package(args.build, name, digest, size)
    dll = PINS["members"]["Tools.dll"]
    require(rf'{dll}\t{PINS["dll_size"]}\tdt_tools/dt_breaker_27366926.dll' in setups,
            "Tools installer does not match equipment baseline")
    accepted = re.search(r'if !\[([^]]+)\]\.contains\(&old\.as_str\(\)\)', studio)
    require(accepted, "Review the Tools upgrade policy")
    for key, old in PINS["upgrades"].items():
        require(old != dll and f'const {key}: &str = "{old}"' in studio
                and key in accepted[1].replace(" ", "").split(","), f"Lost upgrade from {key}")
    for name, digest in PINS["catalogs"].items():
        require(sha((ROOT / "src" / name).read_bytes().replace(b"\r\n", b"\n")) == digest,
                f"Review the updated equipment manifest {name}")
    if args.build:
        check_local(args.build, args.evidence)
    print("Equipment baseline verified", version, "with release artifacts" if args.build else "public pins")


if __name__ == "__main__":
    main()
