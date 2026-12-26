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
    with zipfile.ZipFile(build / PINS["steam_020"]["name"]) as archive:
        files = PINS["steam_files"]
        name = "dt_breaker_27535554.dll"
        rotors = {}
        for line in (ROOT / "src/official_1548.tsv").read_text().splitlines():
            digest, size, rel = line.split(chr(9))
            if rel.startswith("dt_tools/builds/27366926/machines/excavator_") and rel.endswith(".toml"):
                rotors[rel[9:].replace("27366926","27535554")] = digest
        require(len(rotors)==22 and sorted(archive.namelist()) == sorted(files) == sorted([name,"mod.toml",*rotors]), "Unexpected Steam payload")
        for item, digest in rotors.items():
            require(files[item]==digest, "Unverified attachment definition")
        for item, expected in files.items():
            require(sha(archive.read(item)) == expected, "Wrong Steam plugin or card")
        data = archive.read(name)
        require(data == (build / "prod.dll").read_bytes() and b"dt_build_27535554" in data,
                "Plugin missing, stale or for another game")
        require(not any(s in data for s in (b"skin audit ", b"garage QA open=", b"driveqa.keys")),
                "Test build in current Steam package")
        require(name in tomllib.loads(archive.read("mod.toml").decode("utf8"))["plugins"], "Unlisted Tools plugin")
    with zipfile.ZipFile(build / PINS["high_pass"]["name"]) as archive:
        entries = (ROOT / "src/updater/studio/high_pass.tsv").read_text().splitlines()
        require(len(entries) == 59, "Review High Pass inventory")
        paths = set()
        for row in entries:
            digest, size, path = row.split("\t")
            require(path.startswith("mods/") and ".." not in path and path not in paths,
                    "Unrecognized snowcat path")
            paths.add(path)
            data = archive.read(path)
            require(len(data) == int(size) and sha(data) == digest, f"Unexpected {path}")
        require(len({p.split("/")[1] for p in paths}) == 9, "Incomplete winter bundle")
        require(sorted(p for p in archive.namelist() if p.startswith("mods/")) == sorted(paths),
                "Unreviewed winter files")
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
    # A Steam port adds a new build-specific plugin beside the previous one.
    # Keep the immutable, independently verified base archives on their original tag.
    base = PINS["base_version"]
    require(base == "1.5.74", "Review the shared base release")
    for group in ("steam_020", "high_pass", "visual", "visual_patch"):
        entry = PINS[group]
        src = (ROOT / "src/updater/studio" / (group.split("_patch")[0] + ".rs")).read_text(encoding="utf8")
        for pin in ("name", "size", "sha256"):
            require(str(entry[pin]) in src, f"Review the {group} {pin} pin")
        tag = {"high_pass": "1.5.75", "steam_020": "1.5.87", "visual": "1.5.82", "visual_patch": "1.5.83"}[group]
        require(f'"v{tag}"' in src, f"Review the {group} download tag")
        if args.build:
            check_package(args.build, entry["name"], entry["sha256"], entry["size"])
    # the new look, the bigger machines and the renewed files (1.5.86)
    for entry, source in ((PINS["look"], "visual.rs"), (PINS["renewed"], "renewed.rs"), *((x, "bigger.rs") for x in PINS["bigger"])):
        src = (ROOT / "src/updater/studio" / source).read_text(encoding="utf8")
        for pin in ("name", "size", "sha256"):
            require(str(entry[pin]) in src, f"Review the {entry['name']} {pin} pin")
        # a file that did not change stays on the release it came with
        tag = re.search(r"-(\d+\.\d+\.\d+)\.", entry["name"])
        require(tag and f'"v{tag[1]}"' in src, f"Review the {entry['name']} download tag")
        if args.build:
            check_package(args.build, entry["name"], entry["sha256"], entry["size"])
    for group, prefix, title in (("tools", "TOOLS_", "Equipment-Spawner-Tools"), ("art", "", "Machine-Art")):
        entry = PINS[group]
        name, digest, size = entry["name"], entry["sha256"], entry["size"]
        require(name == f"{title}-{base}.zip" and f'const {prefix}ARCHIVE: &str = "{name}";' in studio
                and f'const {prefix}HASH: &str = "{digest}";' in studio
                and f'({prefix}ARCHIVE, "v{base}", {size}, {prefix}HASH)' in studio,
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
