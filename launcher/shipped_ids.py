"""Writes shipped_ids.txt: every mod id in every GitHub release pack, read by HTTP range requests (only each zip's
directory and pack.toml are fetched, about 100 KiB a pack). Needs gh. Run from the launcher folder:
    python shipped_ids.py
"""
import io, json, subprocess, sys, tomllib, urllib.request, zipfile, re

class Http(io.RawIOBase):
    def __init__(self, url, size):
        r = urllib.request.urlopen(urllib.request.Request(url, method="HEAD"))
        self.url, self.size, self.pos, self.got = r.geturl(), size, 0, 0
    def seekable(self): return True
    def readable(self): return True
    def tell(self): return self.pos
    def seek(self, o, w=0):
        self.pos = o if w == 0 else self.pos + o if w == 1 else self.size + o
        return self.pos
    def read(self, n=-1):
        if n is None or n < 0: n = self.size - self.pos
        n = min(n, self.size - self.pos)
        if n <= 0: return b""
        req = urllib.request.Request(self.url, headers={"Range": f"bytes={self.pos}-{self.pos + n - 1}"})
        d = urllib.request.urlopen(req).read()
        self.pos += len(d); self.got += len(d)
        return d
    def readinto(self, b):
        d = self.read(len(b)); b[:len(d)] = d; return len(d)

PACK = re.compile(r"\.(dtpack|dtbase|dtpublic|dtstage.*)$")

def ids_in(z, where):
    names = z.namelist()
    if "pack.toml" in names:
        t = tomllib.loads(z.read("pack.toml").decode())
        return {(where, t.get("name", "")): [m["id"] for m in t.get("mod", [])]}
    out = {}
    for n in names:
        if PACK.search(n):
            zi = z.getinfo(n)
            if zi.compress_type != zipfile.ZIP_STORED:
                print("  nested pack compressed, skipped:", n, file=sys.stderr); continue
            with z.open(n) as f:
                out.update(ids_in(zipfile.ZipFile(io.BufferedReader(Sub(f, zi.file_size), 1 << 16)), where + "/" + n))
    if not out:
        mods = sorted({m.group(1) for n in names if (m := re.match(r"(?:.*/)?mods/([^/.][^/]*)/mod\.toml$", n))})
        if mods: out[(where, "(mods folder)")] = mods
    return out

class Sub(io.RawIOBase):
    def __init__(self, f, size): self.f, self.size = f, size
    def seekable(self): return True
    def readable(self): return True
    def tell(self): return self.f.tell()
    def seek(self, o, w=0): return self.f.seek(o, w)
    def readinto(self, b):
        d = self.f.read(len(b)); b[:len(d)] = d; return len(d)

def assets():
    tags = subprocess.run(["gh", "release", "list", "-L", "500", "--json", "tagName", "-q", ".[].tagName"], capture_output=True, text=True, check=True).stdout.split()
    for t in tags:
        out = subprocess.run(["gh", "release", "view", t, "--json", "assets", "-q", '.assets[]|.name+" "+(.size|tostring)+" "+.url'], capture_output=True, text=True, check=True).stdout
        for line in out.splitlines():
            yield (t, *line.split())

ids = set()
for tag, name, size, url in assets():
    if name.endswith(".exe"):
        continue
    h = Http(url, int(size))
    try:
        found = ids_in(zipfile.ZipFile(io.BufferedReader(h, 1 << 16)), f"{tag}/{name}")
    except Exception as x:
        sys.exit(f"{tag}/{name} could not be read ({x}): nothing written")
    for (w, pn), v in found.items():
        print(f"{w}: {pn!r} {len(v)} ids", file=sys.stderr)
        ids |= set(v)
ids.discard("my_spawns")
HEAD = """# Every mod id a GitHub release pack of the launcher has carried, written by shipped_ids.py from each pack's
# pack.toml. Run it again after a release that adds mods.
# Update and the leftover check remove a folder with one of these ids when the release set beside the
# launcher no longer carries it. Ids not in this list (the player's own mods) are never touched.
"""
open("shipped_ids.txt", "w", newline="
").write(HEAD + "
".join(sorted(ids)) + "
")
print(f"{len(ids)} ids written", file=sys.stderr)
