"""Developer-only Windows build/test driver. All game output stays under local/."""
import argparse
from collections import Counter
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import shutil
import subprocess
import sys
import tarfile
import tempfile
import time
import urllib.request
import zipfile

ROOT = Path(__file__).resolve().parents[1]
LOCAL = ROOT / "local"
KIT = LOCAL / "kirikae"
INPUT = LOCAL / "input"
OUT = LOCAL / "native"
GAME_TARGET = LOCAL / "target"
NAME = "three-hopes"
EXE = OUT / (NAME + ".exe")
PROJECT = OUT / (NAME + "-build")
PROFILE = LOCAL / "v65536" / "profile.json"
REV = "304a1093114f9ddbe268897e2ddb5576676d9b11"
ARCHIVE_HASH = "3c641cc6459022ed73df76a0d260fd707402983eb1287be4ae8ce49b84ba7b2c"
SDL_ARCHIVE = "274a51d063f1e66dc4a529af80e52e5f9de382be3f045b84f0560d76b277f417"
SDL_FILES = {
    "SDL3.dll": "6cffcf8abea2d0368ac7685e1e9bdf02a4f8d02bc33f623801f5898de70c9aa1",
    "LICENSE.txt": "1c040b8271b37e5076359f8fd54240e371114112924d2df81ef87c7d6a1dfdfd",
}
ROMFS_HASH = "b642fc30827a0d4165bd1764dfb8c1e37bdaee46139013da89b20fc523b8a9ca"
MODULES = {
    "main": "4a3c207c7fcc5f9f87fbbdec93210b07f7680bb9b19593066ca6601aacc8baa4",
    "main.npdm": "4dcc1359b45bf72b7964c03bf9f6662bba9ea12d4b84c8c46aceaa9eb38d8b32",
    "rtld": "a977ae6f4952aad94e1c69e6b4ae6a7526824fea5ff01abd7271d81ac737a624",
    "sdk": "f2d8d3399b0a4ed2db0d634f50cca6a0381c182f26d644e9be45841851c22f1a",
    "subsdk0": "7e78c99d9b95dd05585df59f3fa05904c058577bde29b921e2bc3e17a9ece9a1",
}


def fetch_source():
    """Explicit developer action, never called by the game or launcher."""
    if KIT.exists():
        sys.exit("Existing local/kirikae checkout left untouched")
    LOCAL.mkdir(exist_ok=True)
    url = f"https://codeload.github.com/Cor3Duo/kirikae/tar.gz/{REV}"
    with tempfile.TemporaryDirectory(dir=LOCAL) as tmp:
        archive = Path(tmp) / "kirikae.tar.gz"
        with urllib.request.urlopen(url, timeout=60) as response, archive.open("xb") as out:
            shutil.copyfileobj(response, out)
        with archive.open("rb") as stream:
            if hashlib.file_digest(stream, "sha256").hexdigest() != ARCHIVE_HASH:
                sys.exit("Kirikae source hash mismatch; inspect upstream before updating")
        with tarfile.open(archive) as source:
            source.extractall(tmp, filter="data")
        (Path(tmp) / ("kirikae-" + REV)).rename(KIT)


def fetch_sdl():
    folder = LOCAL / "sdl3"
    if folder.exists():
        check_sdl()
        return
    LOCAL.mkdir(exist_ok=True)
    url = "https://github.com/libsdl-org/SDL/releases/download/release-3.4.22/SDL3-3.4.22-win32-x64.zip"
    with tempfile.TemporaryDirectory(dir=LOCAL) as tmp:
        archive = Path(tmp) / "sdl.zip"
        with urllib.request.urlopen(url, timeout=60) as response, archive.open("xb") as out:
            shutil.copyfileobj(response, out)
        if hashlib.sha256(archive.read_bytes()).hexdigest() != SDL_ARCHIVE:
            sys.exit("Unexpected SDL archive")
        staged = Path(tmp) / "sdl3"
        staged.mkdir()
        with zipfile.ZipFile(archive) as bundle:
            for name in SDL_FILES:
                (staged / name).write_bytes(bundle.read(name))
        check_sdl(staged)
        staged.rename(folder)


def check_sdl(folder=LOCAL / "sdl3"):
    for name, digest in SDL_FILES.items():
        path = folder / name
        if not path.is_file() or hashlib.sha256(path.read_bytes()).hexdigest() != digest:
            sys.exit(f"Expected official SDL 3.4.22 x64 {name}; review local/sdl3 or run fetch-sdl")


def checked_input(path):
    for name, digest in MODULES.items():
        with (path / "exefs" / name).open("rb") as stream:
            if hashlib.file_digest(stream, "sha256").hexdigest() != digest:
                sys.exit(f"Unexpected 1.0.1 module: {name}")
    if (path / "control.nacp").read_bytes()[0x3060:0x3066] != b"1.0.1\0":
        sys.exit("Expected display version 1.0.1")


def command(*args, **kwargs):
    subprocess.run(args, cwd=ROOT, check=True, **kwargs)


def compiler_env():
    # Only this process and its children use the optional portable toolchains.
    env = os.environ.copy()
    if "HOPES_TOOLCHAIN" in env:
        tmp = Path(env["HOPES_TOOLCHAIN"]).resolve()
        rust = tmp / "hopes-rust"
        env.update(CARGO_HOME=str(rust / "cargo"), RUSTUP_HOME=str(rust / "rustup"))
        env["PATH"] = os.pathsep.join([str(rust / "cargo/bin"),
                                       str(tmp / "hopes-cc/mingw64/bin"), env["PATH"]])
        env.setdefault("CARGO_TARGET_DIR", str(rust / "target"))
    env.setdefault("CARGO_TARGET_DIR", str(LOCAL / "target"))
    env["KIRIKAE_RUNTIME"] = str(KIT / "crates/rt")
    env["CARGO_BUILD_JOBS"] = "10"
    env["RUST_MIN_STACK"] = str(256 << 20)
    return env


def stage(compiler, env):
    if not INPUT.exists():
        root = Path(json.loads(PROFILE.read_text(encoding="utf-8"))["Root"])
        checked_input(root)
        # The junction lives only during packing; the image is written beside
        # it under local/, leaving the player's source tree untouched.
        with tempfile.TemporaryDirectory(dir=LOCAL) as tmp:
            staged = Path(tmp) / "input"
            (staged / "exefs").mkdir(parents=True)
            for name in MODULES:
                shutil.copyfile(root / "exefs" / name, staged / "exefs" / name)
            shutil.copyfile(root / "control.nacp", staged / "control.nacp")
            link = staged / "romfs"
            command("powershell.exe", "-NoProfile", "-NonInteractive", "-Command",
                    "$ErrorActionPreference='Stop'\n"
                    "New-Item -ItemType Junction -Path $env:HOPES_LINK -Target $env:HOPES_ROMFS",
                    env=dict(env, HOPES_LINK=str(link), HOPES_ROMFS=str(root / "romfs")))
            try:
                command(compiler, "info", staged, env=env)
            finally:
                link.rmdir()
            verify_romfs(staged)
            staged.rename(INPUT)
    else:
        verify_romfs(INPUT)
    checked_input(INPUT)


def verify_romfs(folder):
    image = folder / "romfs.bin"
    with image.open("rb") as stream:
        if image.stat().st_size != 0x3571A153C or hashlib.file_digest(stream, "sha256").hexdigest() != ROMFS_HASH:
            sys.exit("Packed RomFS differs from the local 1.0.1 baseline")


def adapt_runtime():
    """Small, repeatable local adaptations to the pinned MIT Kirikae sources."""
    runpy.run_path(str(ROOT / "tools/ports.py"))["apply"](ROOT)
    src = KIT / "crates/rt/src"
    changes = [
        ("services/fs.rs", "d0d0112296b0ae3f75645bf4e669795c35b2f32113dd9ba5f2bd97b3b084292c",
         "51..=53 => {\n                let a = &req.data;",
         """51..=53 => {
                // Three Hopes: a different application's save is not this game's
                // home directory. No demo or other titles are mounted here.
                let requested = req.u64(8);
                if p.title_id == 0x010071f0143ea000 && requested != 0 && requested != p.title_id {
                    p.warn_once(format!("Three Hopes: no external save mounted for {requested:016x}"));
                    return Reply::err(TARGET_NOT_FOUND);
                }
                let a = &req.data;"""),
        ("process.rs", "d12a1ef654c780878f28d18f671ba424732c8b0fb91595d591dd6f2057798e67",
         "    crate::coverage::start();\n    crate::usage::start(exe.title_id.unwrap_or(0));",
         """    let mut exe = exe;
    if exe.title_id == Some(0x010071f0143ea000) {
        // Keep the asset location relative to the private developer build.
        let image = std::env::current_exe().ok().and_then(|path| {
            Some(path.parent()?.parent()?.join("input").join("romfs.bin"))
        });
        if let (Some(path), Some(rom)) = (image, exe.romfs.as_mut())
            && path.metadata().is_ok_and(|m| m.is_file() && m.len() == rom.size) {
            rom.path = path;
        } else {
            eprintln!("Three Hopes: missing or incomplete local/input/romfs.bin");
            std::process::exit(5);
        }
    }
    crate::coverage::start();
    crate::usage::start(exe.title_id.unwrap_or(0));"""),
    ]
    tick="        (self.start.elapsed().as_nanos() * TICK_HZ as u128 / 1_000_000_000) as u64"
    paused="""        let ns=self.menu_time();
        #[cfg(windows)]
        let ns=crate::display::recomp_menu::elapsed(ns);
        (ns as u128 * TICK_HZ as u128 / 1_000_000_000) as u64
    }
    pub(crate) fn menu_time(&self)->u64 {
        self.start.elapsed().as_nanos() as u64"""
    dispatch="    run_until(c, ret, sp);"
    fixed="""    // Three Hopes 1.0.1: copy of the per-view render parameters. The
    // independent X/Y factors are applied after RenderResolutionRatio.
    if ret==0x9313aa0 && c.x[2]==0x122c && c.x[1]==sp.wrapping_add(0x7fac)
        && c.x[0]==c.x[25].wrapping_add(0xd7c) && c.x[23]==sp.wrapping_add(0x7230)
        && crate::display::display_settings::Settings::current().dynamic==1 {
        let view=c.x[23];
        if c.ld32(view+0x1824)==0x3f800000 && c.ld64(view+0x1848)==0x3f4000003f400000 {
            c.st64(view+0x1848,0x3f8000003f800000);
        }
    }
    run_until(c, ret, sp);"""
    for name, digest, before, after in changes:
        path = src / name
        text = path.read_text(encoding="utf-8")
        original = text.replace(after, before)
        if name=="process.rs":
            original=original.replace(paused,tick).replace(fixed,dispatch)
        if hashlib.sha256(original.encode()).hexdigest() != digest or original.count(before) != 1:
            sys.exit(f"Unexpected upstream source for {name}; review local changes")
        patched=original.replace(before, after)
        if name=="process.rs":patched=patched.replace(tick,paused).replace(dispatch,fixed)
        if patched!=text:
            path.write_text(patched, encoding="utf-8", newline="\n")


def local_runtime(env, project=PROJECT):
    # The GNU build of OpenH264 links against the MinGW C++ runtime.
    # Keep these private dependencies beside this specific local binary.
    if "HOPES_TOOLCHAIN" in env:
        bin_dir = Path(env["HOPES_TOOLCHAIN"]) / "hopes-cc/mingw64/bin"
        for name in ("libstdc++-6.dll", "libgcc_s_seh-1.dll", "libwinpthread-1.dll"):
            shutil.copyfile(bin_dir / name, OUT / name)
    notices = OUT / "notices"
    notices.mkdir(exist_ok=True)
    for src, dst in [(LOCAL / "sdl3/SDL3.dll", OUT / "SDL3.dll"),
                     (LOCAL / "sdl3/LICENSE.txt", notices / "SDL3-LICENSE.txt")]:
        shutil.copyfile(src, dst)
    for name in ("LICENSE-MIT", "LICENSE-APACHE", "LEGAL.md"):
        shutil.copyfile(KIT / name, notices / ("Kirikae-" + name))
    shutil.copyfile(ROOT / "NOTICES.md", notices / "NOTICES.md")
    shutil.copyfile(LOCAL / "fsr/license.txt", notices / "AMD-FSR-LICENSE.txt")
    cargo = shutil.which("cargo", path=env["PATH"])
    host = subprocess.check_output([shutil.which("rustc", path=env["PATH"]), "-vV"],
                                   text=True, env=env)
    target = next(s.split(": ")[1] for s in host.splitlines() if s.startswith("host: "))
    metadata = subprocess.check_output(
        [cargo, "metadata", "--locked", "--offline", "--manifest-path",
         project / "Cargo.toml", "--format-version", "1", "--filter-platform", target],
        env=env)
    lines = []
    for pkg in json.loads(metadata)["packages"]:
        name = pkg["name"] + "-" + pkg["version"]
        lines.append(f"{name}  {pkg['license']}  {pkg.get('repository') or ''}")
        for f in Path(pkg["manifest_path"]).parent.iterdir():
            if f.is_file() and f.name.upper().startswith(("LICENSE", "COPYING", "NOTICE")):
                (notices / name).mkdir(exist_ok=True)
                shutil.copyfile(f, notices / name / f.name)
    (notices / "cargo.txt").write_text("\n".join(lines), encoding="utf-8")


def combine_profiles(paths):
    """Keep earlier startup targets when later runs discover more callees."""
    counts = Counter()
    for path in paths:
        tag = Path(str(path) + ".guest")
        if tag.exists() and tag.read_text().strip() != "059fdc278fb46e37":
            sys.exit(f"Wrong executable identity: {path}")
        text = path.read_text(encoding="utf-8")
        if not text.startswith("# kirikae:") or not text.endswith("\n"):
            sys.exit(f"Invalid Kirikae profile: {path}")
        for line in text.splitlines()[1:]:
            if not line.strip() or line.startswith("#"):
                continue
            pc, count = line.split()
            counts[int(pc, 16)] += int(count)
    if not counts:
        sys.exit("No entries in the supplied profiles")
    result = LOCAL / "v65536" / "combined.profile"
    result.write_text("# kirikae: combined Three Hopes 1.0.1 run profiles\n" +
                      "".join(f"{pc:x} {counts[pc]}\n" for pc in sorted(counts)),
                      encoding="utf-8", newline="\n")
    return result


def build(args):
    env = compiler_env()
    cargo = shutil.which("cargo", path=env["PATH"])
    if not cargo:
        sys.exit("Rust toolchain missing: cargo.exe is required")
    target = Path(env["CARGO_TARGET_DIR"])
    check_sdl()
    adapt_runtime()
    if args.action == "link":
        games = GAME_TARGET / "kirikae-games"
        project = LOCAL / "optimized" / PROJECT.name if args.optimized else PROJECT
        command(cargo, "build", "--release", "--locked", "--manifest-path",
                project / "Cargo.toml", "--target-dir", games, env=env)
        if args.candidate:
            candidate = LOCAL / "candidate"
            candidate.mkdir(exist_ok=True)
            for name in ("libstdc++-6.dll", "libgcc_s_seh-1.dll", "libwinpthread-1.dll"):
                shutil.copyfile(OUT / name, candidate / name)
            shutil.copyfile(LOCAL / "sdl3/SDL3.dll", candidate / "SDL3.dll")
            shutil.copyfile(games / "release" / EXE.name, candidate / EXE.name)
            return
        shutil.copyfile(games / "release" / EXE.name, EXE)
        local_runtime(env, project)
        return
    compiler = target / "release/kirikae.exe"
    command(cargo, "build", "--release", "--locked", "--manifest-path",
            KIT / "Cargo.toml", "-p", "kirikae", env=env)
    stage(compiler, env)
    extra = ["--profile", combine_profiles(args.profile)] if args.profile else ["--no-profile"]
    command(compiler, "build", INPUT, "-o", OUT, "--name", NAME, "-j", "10",
            "--plugin", ROOT / "native", *extra, env=dict(env, CARGO_TARGET_DIR=str(GAME_TARGET)))
    local_runtime(env)


def probe(args):
    if not args.label.isascii() or not args.label.replace("-", "").isalnum():
        sys.exit("Use letters, numbers and hyphens for each new probe label")
    folder = LOCAL / "checks" / args.label
    folder.mkdir(parents=True, exist_ok=False)
    frames = folder / "frames"
    frames.mkdir()
    env = {k: v for k, v in os.environ.items() if not k.startswith("KIRIKAE_")}
    env.update(RECOMPLAUNCHER_DATA=str(folder), KIRIKAE_STATS="1", KIRIKAE_MUTE="1",
               KIRIKAE_FRAME_DUMP=str(frames), KIRIKAE_FRAME_DUMP_EVERY=str(args.interval),
               KIRIKAE_FRAME_DUMP_COUNT="300", KIRIKAE_INPUT=args.buttons)
    exe = LOCAL / "candidate" / EXE.name if args.candidate else EXE
    if args.targets:
        targets = folder / "targets"
        targets.mkdir()
        env.update(KIRIKAE_TARGET_DUMP=str(targets), KIRIKAE_TARGET_DUMP_EVERY=str(args.targets))
    if args.gpu_frame:
        env.update(KIRIKAE_TRACE_GPU="1", KIRIKAE_TRACE_GPU_FROM=str(args.gpu_frame), KIRIKAE_TRACE_GPU_COUNT="1")
    if not args.window:
        env["KIRIKAE_HEADLESS"] = "1"
    if args.trace:
        env["KIRIKAE_TRACE_IPC"] = "1"
    if args.serial:
        env["KIRIKAE_PARALLEL"] = "0"
    log = folder / "boot.log"
    start = time.monotonic()
    with log.open("wb") as stream:
        try:
            result = subprocess.run([exe], cwd=exe.parent, env=env, stdout=stream,
                                    stderr=subprocess.STDOUT, timeout=args.seconds)
            status = result.returncode
        except subprocess.TimeoutExpired:
            status = "time limit"
    captures = sorted(frames.glob("*.png"))
    # Frame dumps may be blank, so leave visual verification to the tester.
    stats = []
    with log.open(encoding="utf-8", errors="replace") as stream:
        for line in stream:
            match = re.search(r"\[\s*(\d+)s\] (\d+) frames .*?(\d+) native calls, (\d+) interpreted", line)
            if match:
                stats.append(dict(zip(("seconds", "frames", "nativeCalls", "interpretedInstructions"),
                                      map(int, match.groups()))))
    info = {"exit": status, "elapsed": round(time.monotonic() - start, 2),
            "framesSaved": len(captures), "window": args.window, "input": args.buttons,
            "stats": stats}
    (folder / "probe.json").write_text(json.dumps(info, indent=2), encoding="utf-8")
    print(info)
    if status not in ("time limit", 0) or len(captures) < 2:
        with log.open("rb") as stream:
            stream.seek(max(0, log.stat().st_size - 1500))
            print(stream.read().decode("utf-8", "replace"))
        sys.exit(1)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_subparsers(dest="action", required=True)
    actions.add_parser("build").add_argument("--profile", type=Path, action="append")
    link = actions.add_parser("link")
    link.add_argument("--candidate", action="store_true")
    link.add_argument("--optimized", action="store_true", help="Link the profiled objects in local/optimized")
    test = actions.add_parser("probe")
    actions.add_parser("fetch-source")
    actions.add_parser("fetch-sdl")
    test.add_argument("label")
    test.add_argument("--seconds", type=int, default=45)
    test.add_argument("--buttons", default="")
    test.add_argument("--window", action="store_true")
    test.add_argument("--candidate", action="store_true")
    test.add_argument("--interval", type=int, default=60)
    test.add_argument("--targets", type=int)
    test.add_argument("--gpu-frame", type=int)
    test.add_argument("--trace", action="store_true")
    test.add_argument("--serial", action="store_true")
    args = parser.parse_args()
    if os.environ.get("RECOMPLAUNCHER") == "1":
        sys.exit("This developer tool is not a RecompLauncher setup step")
    if args.action == "fetch-source":
        fetch_source()
    elif args.action == "fetch-sdl":
        fetch_sdl()
    elif args.action == "probe":
        probe(args)
    else:
        build(args)
