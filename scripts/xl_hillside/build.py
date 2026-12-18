"""Build one opt-in local configuration pack for Steam 27366926. Python 3.11+."""
import argparse
import hashlib
import io
from pathlib import Path
import tomllib
import zipfile

HERE = Path(__file__).resolve().parent
ID = "xl_hillside_trial"
XL = "machines/dozer_xl.toml"
DIRT = "materials/materials.toml"
MACHINE_HASH = "a4eb849e31d2679a40001e31af5433c0f9eb05903fe0f35efe5dcde5f6f1f43c"
MATERIALS_HASH = "ab66a569051ac5ec38f64089845c644e42ffe52b64a5356d8384d2931df19ea9"


def digest(data):
    return hashlib.sha256(data).hexdigest()


def read_config(path, expected):
    if path.stat().st_size > 65536:
        raise ValueError(f"Unexpected file size for {path}")
    data = path.read_bytes()
    if digest(data) != expected:
        raise ValueError(f"Unsupported or customized input at {path}. Keep your copy.")
    return data.decode("utf-8").replace("\r\n", "\n")


def windows_text(text):
    return text.replace("\r\n", "\n").replace("\n", "\r\n").encode("utf-8")


def machine(source):
    expected = tomllib.loads(source)
    expected["wheels"].update(
        axle_y=-0.72, mount="tyre", hub_y=-0.87, tyre_freq=4.0,
        tyre_damping=0.86, rim_radius=0.405, tyre_pressure=140,
    )
    expected["arm"]["lift_start_deg"] = 1.5
    result = source.replace("axle_y = -0.87", "axle_y = -0.72")
    result = result.replace(
        'mount = "rigid"',
        'mount = "tyre"\nhub_y = -0.87\ntyre_freq = 4.0\ntyre_damping = 0.86\n'
        'rim_radius = 0.405\ntyre_pressure = 140',
    )
    result = result.replace("lift_start_deg = 2.0", "lift_start_deg = 1.5")
    if tomllib.loads(result) != expected:
        raise ValueError("Unexpected XL settings")
    return windows_text(result)


def materials(source):
    expected = tomllib.loads(source)
    dirt, = [m for m in expected["material"] if m["name"] == "dirt"]
    dirt.update(bearing=3000000, bearing_full_m=0.03, bearing_gain=4200000)
    prefix, name, rest = source.partition('name = "dirt"')
    block, separator, suffix = rest.partition("[[material]]")
    new = block.replace("bearing = 615000", "bearing = 3000000")
    new = new.replace("bearing_full_m = 0.15", "bearing_full_m = 0.03")
    new = new.replace("bearing_gain = 200000", "bearing_gain = 4200000")
    result = prefix + name + new + separator + suffix
    if tomllib.loads(result) != expected:
        raise ValueError("Unexpected change outside the three dirt bearing fields")
    return windows_text(result)


def assemble(game):
    manifest = (HERE / "pack.toml").read_text(encoding="utf-8")
    meta = tomllib.loads(manifest)
    with (game / "dirttown.exe").open("rb") as stream:
        if hashlib.file_digest(stream, "sha256").hexdigest() != meta["game"]["exe_sha256"]:
            raise ValueError("Requires the stock Steam executable for build 27366926")
    mods = game / "mods"
    files = {
        XL: machine(read_config(mods / "xl_traction" / XL, MACHINE_HASH)),
        DIRT: materials(read_config(mods / "ap655f_finish" / DIRT, MATERIALS_HASH)),
        "mod.toml": windows_text((HERE / "mod.toml").read_text(encoding="utf-8")),
    }
    actual = {k: (len(data), digest(data)) for k, data in files.items()}
    mod, = meta["mod"]
    pinned = {f["path"]: (f["size"], f["sha256"]) for f in mod["file"]}
    if actual != pinned or mod["id"] != ID or meta["order"] != [ID]:
        raise ValueError("Generated files differ from the tested pack")
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w", zipfile.ZIP_DEFLATED) as archive:
        for name, data in files.items():
            archive.writestr(f"mods/{ID}/{name}", data)
        archive.writestr("pack.toml", manifest)
    return buf.getvalue()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("game", type=Path, help="Dirt Town folder containing dirttown.exe")
    parser.add_argument("output", type=Path, help="New .dtpack file outside the game")
    args = parser.parse_args()
    game = args.game.resolve(strict=True)
    output = args.output.resolve()
    if output.is_relative_to(game) or output.suffix.lower() != ".dtpack" or args.output.is_symlink():
        parser.error("Choose a new .dtpack file outside the game folder")
    try:
        data = assemble(game)
        with output.open("xb") as stream:
            stream.write(data)
    except (OSError, ValueError) as exc:
        parser.error(str(exc))
    print(f"Created {output}. Import only on matched test installs.")


if __name__ == "__main__":
    main()
