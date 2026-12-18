"""Run with Python 3.11+ from this folder. Only synthetic data is needed."""
from pathlib import Path
from tempfile import TemporaryDirectory
import tomllib
import unittest

import build


class ProfileTests(unittest.TestCase):
    def test_only_target_fields_change(self):
        raw = """[wheels]
axle_y = -0.87
width = 1.65
mount = "rigid"
[arm]
lift_start_deg = 2.0
hold_gain = 16
[drive]
top_speed = 8
"""
        result = tomllib.loads(build.machine(raw).decode())
        self.assertEqual(result["wheels"]["axle_y"], -0.72)
        self.assertEqual(result["wheels"]["width"], 1.65)
        self.assertEqual(result["wheels"]["mount"], "tyre")
        self.assertEqual(result["arm"], {"lift_start_deg": 1.5, "hold_gain": 16})
        self.assertEqual(result["drive"], {"top_speed": 8})

    def test_dirt_only(self):
        block = "\nbearing = 615000\nbearing_gain = 200000\nbearing_full_m = 0.15\n"
        raw = '[[material]]\nname = "dirt"' + block + '[[material]]\nname = "sand"' + block
        result = tomllib.loads(build.materials(raw).decode())["material"]
        self.assertEqual(result[0]["bearing"], 3000000)
        self.assertEqual(result[0]["bearing_gain"], 4200000)
        self.assertEqual(result[0]["bearing_full_m"], 0.03)
        self.assertEqual(result[1], tomllib.loads(raw)["material"][1])

    def test_custom_files_rejected(self):
        with TemporaryDirectory() as tmp:
            f = Path(tmp) / "settings.toml"
            f.write_bytes(b"custom = true")
            with self.assertRaises(ValueError):
                build.read_config(f, build.MACHINE_HASH)
            self.assertEqual(f.read_bytes(), b"custom = true")
            (Path(tmp) / "dirttown.exe").write_bytes(b"synthetic")
            with self.assertRaises(ValueError):
                build.assemble(Path(tmp))

    def test_manifest_scope(self):
        meta = tomllib.loads((build.HERE / "pack.toml").read_text(encoding="utf-8"))
        self.assertEqual(meta["order"], [build.ID])
        mod, = meta["mod"]
        self.assertEqual(mod["plugins"], [])
        self.assertEqual(mod["code"], [])
        self.assertEqual({f["path"] for f in mod["file"]}, {build.DIRT, build.XL, "mod.toml"})
        info = (build.HERE / "mod.toml").read_text(encoding="utf-8")
        pinned = next(f for f in mod["file"] if f["path"] == "mod.toml")
        self.assertEqual(build.digest(build.windows_text(info)), pinned["sha256"])


if __name__ == "__main__":
    unittest.main()
