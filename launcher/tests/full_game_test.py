"""full_game_test.py: the launcher on both games, through its command line, on throwaway copies only. 2026-12-04.

  python -I tests/full_game_test.py [--launcher EXE] [--old-launcher EXE] [--work DIR] [--keep] [--gui]

Nothing here starts a game, and nothing is run on a Steam folder or on the launcher's real settings: every call gets
DT_LAUNCHER_STEAM_ROOT (a made-up Steam folder under the work folder) and DT_LAUNCHER_CONFIG (a settings file there).
Read only: D:\\dt_full_clean_27140130 (the full game's stock files) and the demo folder's dirttown.exe.orig and
data.pack.orig. Written: only the work folder (default D:\\dt_port_work\\t2\\work, about 1.2 GB, removed at the end
unless --keep).
  --launcher      the launcher under test, carrying the sideloader for both builds (default target/release)
  --old-launcher  a build of the same source carrying the demo-only sideloader, for the "does not know this build" check
  --gui           also take pictures of the window on both copies (off the screen, no focus), into <work>\\shots
"""
import hashlib, http.server, json, os, shutil, subprocess, sys, threading, time, zipfile

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FULL_SRC = r"D:\dt_full_clean_27140130"
DEMO_SRC = r"D:\SteamLibrary\steamapps\common\Dirt Town Demo"
FULL = dict(name="Dirt Town", app=5275590, build=27140130, exe="2c00bcf74f0c00ba3afa26fb5290cf8ffe9e77e64d12885ad0e3b2d5cff731ee",
            pack="50aa0cd265220977800b8cd3fd660cb6b15089bda5784a34d8408dbcf21456c7")
DEMO = dict(name="Dirt Town Demo", app=5471710, build=26690600, exe="d8fddd701778b9c4e19ffeedc68243d49bac983c87e6900cc6d14f6997c0e898",
            pack="11cfc6ea042f327f3a6819517c9075ee4dadd209e1347dfc11dd96213f694264")


def arg(name, default=None):
    a = sys.argv[1:]
    return a[a.index(name) + 1] if name in a else default


LAUNCHER = arg("--launcher", os.path.join(HERE, "target", "release", "DirtTownLauncher.exe"))
OLD = arg("--old-launcher")
W = arg("--work", r"D:\dt_port_work\t2\work")
ENV = dict(os.environ, DT_LAUNCHER_STEAM_ROOT=os.path.join(W, "steam_none"), DT_LAUNCHER_CONFIG=os.path.join(W, "config_none.toml"))
RESULTS = []


def sha(p):
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for b in iter(lambda: f.read(1 << 22), b""): h.update(b)
    return h.hexdigest()


def tree(g):
    out = {}
    for r, _, names in os.walk(g):
        for n in names:
            p = os.path.join(r, n); out[os.path.relpath(p, g).replace(os.sep, "/")] = sha(p)
    return out


def run(*args, game=None, exe=None, env=None, timeout=300):
    cmd = [exe or LAUNCHER, *args] + (["--game", game] if game else [])
    r = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace", env=dict(ENV, **(env or {})), timeout=timeout)
    out = (r.stdout or "").strip()
    print(f"  $ DirtTownLauncher {' '.join(args)}{' --game ' + game if game else ''}   [exit {r.returncode}]")
    for l in out.splitlines(): print("      " + l[:330])
    return r.returncode, out


def check(name, ok, why=""):
    RESULTS.append((name, bool(ok)))
    print(f"{'PASS' if ok else 'FAIL'}  {name}{'  (' + why + ')' if why and not ok else ''}\n", flush=True)


def link_or_copy(src, dst):
    os.makedirs(os.path.dirname(dst), exist_ok=True)
    try: os.link(src, dst)
    except OSError: shutil.copyfile(src, dst)


def setup():
    assert "steamapps" not in W.lower() and os.path.normcase(W) not in (os.path.normcase(FULL_SRC), os.path.normcase(DEMO_SRC))
    shutil.rmtree(W, ignore_errors=True); os.makedirs(W)
    full, demo = os.path.join(W, "full_copy"), os.path.join(W, "demo_copy")
    shutil.copytree(FULL_SRC, full)
    os.makedirs(demo)
    shutil.copyfile(os.path.join(DEMO_SRC, "dirttown.exe.orig"), os.path.join(demo, "dirttown.exe"))
    shutil.copyfile(os.path.join(DEMO_SRC, "data.pack.orig"), os.path.join(demo, "data.pack"))
    shutil.copyfile(os.path.join(DEMO_SRC, "steam_api64.dll"), os.path.join(demo, "steam_api64.dll"))
    assert sha(os.path.join(full, "dirttown.exe")) == FULL["exe"] and sha(os.path.join(full, "data.pack")) == FULL["pack"]
    assert sha(os.path.join(demo, "dirttown.exe")) == DEMO["exe"] and sha(os.path.join(demo, "data.pack")) == DEMO["pack"]
    # two small mods to move about
    for i, body in (("hello_sign", "a = 1\n"), ("second_thing", "b = 2\n")):
        d = os.path.join(W, "src_mods", i); os.makedirs(os.path.join(d, "sites", i))
        open(os.path.join(d, "mod.toml"), "w", newline="\n").write(f'# Test mod {i}.\nid = "{i}"\nversion = "0.0.1"\nsource = ""\nneeds_patches = []\ndepends = []\n')
        open(os.path.join(d, "sites", i, i + ".toml"), "w", newline="\n").write(body)
    return full, demo


def acf(g, build, installdir=None):
    return (f'"AppState"\n{{\n\t"appid"\t\t"{g["app"]}"\n\t"name"\t\t"{g["name"]}"\n\t"installdir"\t\t"{installdir or g["name"]}"\n\t"buildid"\t\t"{build}"\n}}\n')


def fake_steam(root, full=None, demo=None, lib2=False, full_build=None):
    """a made-up Steam folder: libraryfolders.vdf, manifests, and game folders hard-linked to the copies"""
    apps = os.path.join(root, "steamapps"); os.makedirs(apps, exist_ok=True)
    lib = os.path.join(root + "_lib2") if lib2 else root
    esc = lambda p: p.replace("\\", "\\\\")
    open(os.path.join(apps, "libraryfolders.vdf"), "w").write(
        '"libraryfolders"\n{\n\t"0"\n\t{\n\t\t"path"\t\t"%s"\n\t}\n\t"1"\n\t{\n\t\t"path"\t\t"%s"\n\t}\n}\n' % (esc(root), esc(lib)))
    out = {}
    for g, src, where in ((FULL, full, lib), (DEMO, demo, root)):
        if not src: continue
        a = os.path.join(where, "steamapps"); os.makedirs(a, exist_ok=True)
        open(os.path.join(a, f"appmanifest_{g['app']}.acf"), "w").write(acf(g, full_build if (g is FULL and full_build) else g["build"]))
        d = os.path.join(a, "common", g["name"])
        for n in ("dirttown.exe", "data.pack"): link_or_copy(os.path.join(src, n), os.path.join(d, n))
        out[g["name"]] = d
    return out


class Mock(http.server.BaseHTTPRequestHandler):
    info = {}; packs = {}
    def log_message(self, *a): pass
    def do_GET(self):
        if self.path == "/info": body = json.dumps(Mock.info).encode(); ctype = "application/json"
        elif self.path.startswith("/pack/") and self.path[6:-7] in Mock.packs: body = open(Mock.packs[self.path[6:-7]], "rb").read(); ctype = "application/octet-stream"
        else: self.send_response(404); self.send_header("Content-Length", "0"); self.end_headers(); return
        self.send_response(200); self.send_header("Content-Type", ctype); self.send_header("Content-Length", str(len(body))); self.send_header("Connection", "close"); self.end_headers(); self.wfile.write(body)


def main():
    t0 = time.time()
    print(f"launcher under test: {LAUNCHER} ({os.path.getsize(LAUNCHER)} bytes, sha256 {sha(LAUNCHER)[:16]})\nwork folder: {W}\n")
    full, demo = setup()
    before_full, before_demo = tree(full), tree(demo)

    print("== 1. the table, and finding the games through Steam's library folders (a made-up Steam folder)")
    code, out = run("games")
    check("games: both builds in the table, the carried sideloader knows both", code == 0 and out.count("sideloader knows it: yes") == 2 and "knows build 26690600 and 27140130" in out)
    s_both = os.path.join(W, "steam_both"); f_both = fake_steam(s_both, full, demo, lib2=True)
    e_both = {"DT_LAUNCHER_STEAM_ROOT": s_both}
    code, out = run("games", env=e_both)
    lines = [l for l in out.splitlines() if "Steam's manifest" in l]
    check("both installed (two libraries): the full game is listed first and is the one used", code == 0 and len(lines) == 2 and lines[0].strip().startswith("Dirt Town  ") and
          f"without --game: {f_both['Dirt Town']}" in out and "also there: Dirt Town Demo" in out, out)
    code, out = run("status", env=e_both)
    check("status without --game: takes the full game, hashes it, names the build", code == 0 and "Dirt Town build 27140130: game files are stock" in out and f"game folder: {f_both['Dirt Town']}" in out)
    cfg = os.path.join(W, "config_demo.toml"); open(cfg, "w").write("game = '%s'\nauthor = ''\n" % f_both["Dirt Town Demo"])
    code, out = run("status", env=dict(e_both, DT_LAUNCHER_CONFIG=cfg))
    check("the saved setting names the demo: the demo is used though the full game is there", code == 0 and "Dirt Town Demo build 26690600: game files are stock" in out and "saved in the launcher's settings" in out)
    code, out = run("status", game=f_both["Dirt Town Demo"], env=e_both)
    check("--game names the demo: the demo is used", code == 0 and "Dirt Town Demo build 26690600: game files are stock" in out)
    s_demo = os.path.join(W, "steam_demo"); f_demo = fake_steam(s_demo, None, demo)
    code, out = run("status", env={"DT_LAUNCHER_STEAM_ROOT": s_demo})
    check("only the demo installed: the demo is found and used", code == 0 and f"game folder: {f_demo['Dirt Town Demo']}" in out and "Dirt Town Demo build 26690600" in out)
    code, out = run("status")
    check("no game anywhere: one sentence, exit 1", code == 1 and "neither Dirt Town nor Dirt Town Demo was found through Steam; pass --game DIR" in out)

    print("== 2. --game on a test copy of each game (the folder's name says nothing: size, then SHA-256)")
    code, out = run("status", game=full)
    check("status --game <full copy>", code == 0 and "Dirt Town build 27140130: game files are stock; sideloader not installed" in out)
    code, out = run("status", game=demo)
    check("status --game <demo copy>", code == 0 and "Dirt Town Demo build 26690600: game files are stock; sideloader not installed" in out)

    print("== 3. the full copy: sideloader, mods, packs. Then: what changed on disk")
    code, out = run("install", game=full)
    dll = os.path.join(full, "version.dll")
    check("install on the full game: version.dll written, exit 0", code == 0 and os.path.isfile(dll) and "installed: version.dll" in out)
    for m in ("hello_sign", "second_thing"):
        code, out = run("add", os.path.join(W, "src_mods", m), game=full)
        check(f"add {m}", code == 0 and f"added {m}: 2 files" in out)
    code, out = run("disable", "second_thing", game=full); code2, out2 = run("list", game=full)
    check("disable, list", code == 0 and code2 == 0 and "ON  hello_sign" in out2 and "off second_thing" in out2)
    code, out = run("enable", "second_thing", game=full)
    full_pack = os.path.join(W, "full_mods.dtpack")
    code, out = run("export", full_pack, "--name", "Full game test pack", game=full)
    man = zipfile.ZipFile(full_pack).read("pack.toml").decode() if os.path.isfile(full_pack) else ""
    check("export from the full game: the pack records Dirt Town, app 5275590, build 27140130 and both stock hashes",
          code == 0 and 'name = "Dirt Town"' in man and "app_id = 5275590" in man and "build = 27140130" in man and FULL["exe"] in man and FULL["pack"] in man, man[:400])
    code, out = run("inspect", full_pack)
    check("inspect names the build", code == 0 and "for Dirt Town build 27140130, 2 mods" in out)
    code, out = run("remove-mod", "hello_sign", game=full)
    code2, out2 = run("import", full_pack, game=full)
    check("remove-mod, then import of the full game's own pack", code == 0 and code2 == 0 and "every file matched the pack's SHA-256 list" in out2 and "added: hello_sign" in out2 and "replaced: second_thing" in out2)
    code, out = run("export", os.path.join(full, "data.pack"), game=full)
    check("export over data.pack: refused", code == 1 and "not a place for a pack file" in out and sha(os.path.join(full, "data.pack")) == FULL["pack"])
    code, out = run("status", game=full)
    check("status after: stock, sideloader installed, 2 mods on", code == 0 and "game files are stock; sideloader 2.0.0 installed" in out and "mods: 2 installed, 2 on" in out)
    after = tree(full)
    new = sorted(n for n in after if n not in before_full); changed = sorted(n for n in before_full if after.get(n) != before_full[n])
    print("  new files in the full copy:", ", ".join(new)); print("  changed or removed game files:", changed or "none")
    check("the full copy: nothing changed, everything new is version.dll or under mods/", not changed and all(n == "version.dll" or n.startswith("mods/") for n in new) and "version.dll" in new)

    print("== 4. the demo copy: the same, and its pack")
    code, out = run("install", game=demo)
    for m in ("hello_sign", "second_thing"): run("add", os.path.join(W, "src_mods", m), game=demo)
    demo_pack = os.path.join(W, "demo_mods.dtpack")
    code2, out2 = run("export", demo_pack, "--name", "Demo test pack", game=demo)
    man = zipfile.ZipFile(demo_pack).read("pack.toml").decode() if os.path.isfile(demo_pack) else ""
    check("install, add, export on the demo: the pack records Dirt Town Demo, app 5471710, build 26690600", code == 0 and code2 == 0 and 'name = "Dirt Town Demo"' in man and "app_id = 5471710" in man and "build = 26690600" in man and DEMO["exe"] in man)

    print("== 5. a pack of one build into the other game: refused, both builds named")
    m_before = tree(os.path.join(full, "mods"))
    code, out = run("import", demo_pack, game=full)
    check("demo pack into the full game", code == 1 and "This pack was made for Dirt Town Demo build 26690600, and this game folder holds Dirt Town build 27140130: mods need porting between builds, so nothing was imported." in out
          and tree(os.path.join(full, "mods")) == m_before)
    m_before = tree(os.path.join(demo, "mods"))
    code, out = run("import", full_pack, game=demo)
    check("full game pack into the demo", code == 1 and "This pack was made for Dirt Town build 27140130, and this game folder holds Dirt Town Demo build 26690600: mods need porting between builds, so nothing was imported." in out
          and tree(os.path.join(demo, "mods")) == m_before)
    code, out = run("import", demo_pack, game=demo)
    check("demo pack into the demo: still imported", code == 0 and "replaced: hello_sign, second_thing" in out)

    print("== 6. dtserver joins (a stand-in HTTP server on 127.0.0.1 answering /info and /pack; --no-start: no game is started)")
    srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Mock); port = srv.server_address[1]
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    psha = sha(demo_pack); Mock.packs = {psha: demo_pack}
    base = dict(server="dtserver", protocol=1, name="Test server", site="rock_yard", game_port=47101, http_port=port, udp_port=47103, players=0, max_players=8, has_host=True, game_up=False,
                required_patches=[], files=[], packs=[dict(name="demo_mods.dtpack", size=os.path.getsize(demo_pack), sha256=psha, url=f"/pack/{psha}.dtpack")])
    addr = f"127.0.0.1:{port}"
    Mock.info = dict(base, build=26690600)
    code, out = run("servers", addr)
    check("servers: the look-up needs no game folder", code == 0 and "build 26690600" in out and "Test server" in out)
    t_before = tree(full)
    code, out = run("join", addr, "--no-start", game=full)
    check("join a demo dtserver from the full game: refused in one sentence, nothing written", code == 1 and "Dirt Town build 27140130 cannot join a dtserver" in out and tree(full) == t_before
          and not os.path.exists(os.path.join(full, "profiles")) and not os.path.exists(os.path.join(full, "dt_server.toml")) and not os.path.exists(os.path.join(full, "dt_profile.toml")))
    code, out = run("join", addr, "--no-start", game=demo)
    prof = os.path.join(demo, "profiles")
    check("join a demo dtserver from the demo: pack downloaded, checked and put into a profile (as before)", code == 0 and "downloaded [\"demo_mods.dtpack\"]" in out and "2 mods on: hello_sign second_thing" in out and os.path.isdir(prof))
    Mock.info = dict(base, build=27140130)
    code, out = run("join", addr, "--no-start", game=demo)
    check("a server of the other build from the demo: refused, both builds named", code == 1 and "the server runs game build 27140130, and this game folder holds Dirt Town Demo build 26690600" in out)
    code, out = run("join", addr, "--no-start", game=full)
    check("a server that says build 27140130 from the full game: still refused (dtserver is not ported), nothing written", code == 1 and "cannot join a dtserver" in out and tree(full) == t_before)
    srv.shutdown()

    print("== 7. Restore. Full game: only the launcher's own files go, and the folder is as it was at the start")
    code, out = run("restore", "--purge", game=full)
    check("restore --purge on the stock full copy: exit 0, every file's SHA-256 as before, nothing added", code == 0 and "version.dll removed" in out and "mods folder removed" in out and tree(full) == before_full)
    # the full game with a changed exe, .orig files beside it (the demo's stock files, the worst case) and dt_ files
    bad = os.path.join(W, "steam_upd", "steamapps", "common", "Dirt Town"); os.makedirs(bad)
    b = bytearray(open(os.path.join(full, "dirttown.exe"), "rb").read()); b[0x1000] ^= 0xFF; open(os.path.join(bad, "dirttown.exe"), "wb").write(b)
    link_or_copy(os.path.join(full, "data.pack"), os.path.join(bad, "data.pack"))
    shutil.copyfile(os.path.join(demo, "dirttown.exe"), os.path.join(bad, "dirttown.exe.orig")); open(os.path.join(bad, "dt_breaker.dll"), "wb").write(b"x")
    open(os.path.join(W, "steam_upd", "steamapps", "appmanifest_5275590.acf"), "w").write(acf(FULL, 27999999))
    code, out = run("status", game=bad)
    check("a full game Steam has updated (manifest build 27999999, exe changed): said so", code == 0 and "Steam has build 27999999 installed and this launcher knows build 27140130" in out and "going by the exe's size" in out)
    run("install", game=bad); t_bad = tree(bad)
    code, out = run("restore", game=bad)
    t_after = tree(bad)
    check("restore there: version.dll out, the exe NOT written from .orig, dt_ files not moved, one sentence, exit 1",
          code == 1 and "version.dll removed" in out and "dirttown.exe is not the stock file of Dirt Town build 27140130, and on the full game this launcher never writes dirttown.exe or data.pack" in out
          and {k: v for k, v in t_bad.items() if k != "version.dll" and not k.startswith("mods/")} == {k: v for k, v in t_after.items() if not k.startswith("mods/")})
    code, out = run("import", full_pack, game=bad)
    check("import into that folder: refused (not a stock build)", code == 1 and "is not a stock build this launcher knows" in out)
    # the demo as the older installer left it: exe patched in place, pack rebuilt, .orig backups, dt_breaker.dll
    old = os.path.join(W, "demo_old_route"); os.makedirs(old)
    b = bytearray(open(os.path.join(demo, "dirttown.exe"), "rb").read()); b[0x1000] ^= 0xFF; open(os.path.join(old, "dirttown.exe"), "wb").write(b)
    open(os.path.join(old, "data.pack"), "wb").write(open(os.path.join(demo, "data.pack"), "rb").read(1 << 20))
    shutil.copyfile(os.path.join(demo, "dirttown.exe"), os.path.join(old, "dirttown.exe.orig")); shutil.copyfile(os.path.join(demo, "data.pack"), os.path.join(old, "data.pack.orig"))
    open(os.path.join(old, "dt_breaker.dll"), "wb").write(b"x")
    code, out = run("status", game=old)
    check("the demo on the older installer route: recognised by the exe's size", code == 0 and "Dirt Town Demo (going by the exe's size): dirttown.exe and data.pack are not the stock files of build 26690600" in out and "patched on disk by the older installer" in out)
    code, out = run("restore", game=old)
    check("restore on the demo: exe and pack put back from .orig, dt_breaker.dll moved to modded_backup (as before)", code == 0 and sha(os.path.join(old, "dirttown.exe")) == DEMO["exe"] and sha(os.path.join(old, "data.pack")) == DEMO["pack"]
          and os.path.isfile(os.path.join(old, "modded_backup", "dt_breaker.dll")) and not os.path.exists(os.path.join(old, "dt_breaker.dll")))
    code, out = run("restore", "--purge", game=demo)
    left = tree(demo)
    check("restore --purge on the demo copy: game files as before (profiles\\ stays, as it always did)", code == 0 and all(left.get(k) == v for k, v in before_demo.items()) and all(k in before_demo or k.startswith("profiles/") for k in left))

    print("== 8. a version.dll that is not the sideloader")
    for g, where in ((full, "mods/version.dll.before-launcher"), (demo, "version.dll.before-launcher")):
        open(os.path.join(g, "version.dll"), "wb").write(b"some other proxy dll")
        code, out = run("install", game=g)
        check(f"kept as {where} ({'full game: nothing but version.dll beside the exe' if g is full else 'demo: beside the exe, as before'})", code == 0 and open(os.path.join(g, *where.split("/")), "rb").read() == b"some other proxy dll"
              and (g is demo or not os.path.exists(os.path.join(g, "version.dll.before-launcher"))))
        run("restore", "--purge", game=g)
    check("the full copy at the end: every file's SHA-256 as at the start, nothing added", tree(full) == before_full)

    if OLD:
        print("== 9. the same source carrying the demo-only sideloader (loader/target_sideload)")
        code, out = run("games", exe=OLD)
        check("games: that sideloader knows the demo only", code == 0 and "knows build 26690600\n" in out + "\n" and "Dirt Town       app 5275590" in out and out.count("sideloader knows it: NO") == 1)
        code, out = run("install", game=full, exe=OLD)
        check("install on the full game: refused, nothing written", code == 1 and "does not know Dirt Town build 27140130" in out and tree(full) == before_full)
        code, out = run("install", game=demo, exe=OLD)
        check("install on the demo: as before", code == 0 and "installed: version.dll, 1335808 bytes" in out)
        run("restore", "--purge", game=demo, exe=OLD)

    if "--gui" in sys.argv:
        print("== 10. the window, as pictures it takes of itself (off the screen, no focus)")
        shots = os.path.join(W, "shots"); os.makedirs(shots, exist_ok=True)
        run("install", game=full); run("add", os.path.join(W, "src_mods", "hello_sign"), game=full)
        for g, tag, page, extra in ((full, "full", "home", []), (full, "full", "settings", []), (full, "full", "servers", []), (full, "full", "packs", ["--pack", demo_pack]),
                                    (full, "full", "problems", []), (demo, "demo", "home", []), (demo, "demo", "packs", ["--pack", full_pack])):
            out_png = os.path.join(shots, f"{tag}_{page}.png")
            try: code, _ = run("gui", "--page", page, "--shot", out_png, *extra, game=g, timeout=90)
            except subprocess.TimeoutExpired: code = -1
            check(f"picture {tag} {page}", code == 0 and os.path.isfile(out_png) and os.path.getsize(out_png) > 20000)
        run("restore", "--purge", game=full)
        check("the full copy after the pictures: as at the start", tree(full) == before_full)

    bad = [n for n, ok in RESULTS if not ok]
    print(f"{len(RESULTS) - len(bad)} of {len(RESULTS)} checks passed in {time.time() - t0:.0f} s" + ("" if not bad else "; FAILED: " + "; ".join(bad)))
    if "--keep" not in sys.argv and not bad and "--gui" not in sys.argv: shutil.rmtree(W, ignore_errors=True)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
