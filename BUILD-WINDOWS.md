# Three Hopes 1.0.1 — Windows developer build

Read [the private build and credit policy](NOTICES.md) first. This procedure is for a local development machine. The output includes game code. Do not share it. No keys or firmware are used.

## Inputs and environment

- One folder with your own extracted `exefs`, `romfs` and `control.nacp`, already updated to 1.0.1. The local reference includes update v65536. Other versions and layouts have not been tested.
- Windows x64, a Vulkan 1.3 GPU and current drivers. Allow room for a second 14.35 GB RomFS image, the toolchains, compiled objects, and any test captures. This developer build uses ten compilation jobs.
- Python 3.11.4+ with `tarfile` data filtering, Go 1.24+ for input preparation, and Rust including Cargo. The tested GNU setup used Rust 1.101.0 (`stable-x86_64-pc-windows-gnu`), WinLibs GCC 16.2.0 with MinGW-w64 UCRT 14.0.0 r3 and Go 1.27.5. Use trusted tools on `PATH`. For the private toolchain layout on the development machine, `HOPES_TOOLCHAIN` can point to the directory containing `hopes-rust/{rustup,cargo}` and `hopes-cc/mingw64`. The three runtime DLLs in [the notices](NOTICES.md) must match the compiler. The helper copies them when `HOPES_TOOLCHAIN` is set.
- No admin rights. Network access is used for the explicit upstream source fetch, and by Go and Cargo to resolve development dependencies. The executable does not download a game, toolchain or update.

## From a fresh checkout

Run in the project directory. Use the path to the complete extraction in place of the example. `prepare` needs a **new** destination. Keep each version's files separate.

```powershell
New-Item -Type Directory -Force local
go build -trimpath -o build\hopes.exe .
.\build\hopes.exe prepare 'D:\My games\Three Hopes' local\v65536
python tools\native.py fetch-source
python tools\native.py fetch-sdl
python tools\fsr.py
python tools\native.py build
```

`fetch-source` verifies a pinned GitHub source archive before extracting Kirikae to `local/kirikae`. Review the source and licenses before building. `build` adapts the runtime to isolate saves and resolve the packed RomFS relative to the executable. It compiles the CLI, checks the executable files, stages private copies, and uses a temporary directory junction for the read-only RomFS input. The packed image is written into the project. If `local/input` already exists the driver verifies and reuses it. The reviewed packed image is pinned by size and SHA-256, so even a harmless packing difference may require inspection. The generated package still contains private path information. After moving the project, rerun `build` before using `link`.

`fetch-sdl` verifies the official SDL 3.4.22 Windows x64 archive and extracts `SDL3.dll` and its license to `local/sdl3`. `build` and `link` verify both files and copy them to the private build. `tools/fsr.py` downloads the pinned AMD headers, license and Windows x64 glslang archive, verifies their SHA-256 digests and compiles EASU and RCAS under `local/fsr`. `tools/ports.py` checks the generated shader digests and applies the local controller, software keyboard, audio, display, shader and Vulkan changes from `native/ports`. Make changes there; files under `local/kirikae` are regenerated from verified originals in `local/upstream`.

Kirikae's Cranelift backend emits native objects and links the runtime and our `native/` data-path plugin. Close the game before running `python tools\native.py link` to relink an existing build after plugin or runtime changes. To keep the installed executable untouched during testing, run `link --candidate` followed by `probe <label> --candidate`. Use `build` for code-generation changes. Keep both Cargo lockfiles and generated projects local. The `build\hopes.exe` CLI handles individual modules; it is not the full-game executable.

`link --optimized --candidate` uses the existing profiled object list in `local/optimized/three-hopes-build` on the reference machine. A clean build uses `build --profile` with the matching run profiles instead. Both modes require the shaders prepared by `tools/fsr.py`, including `hdr.comp.spv` for scRGB output and the depth-resolve shaders that resample depth at the guest pixel centers. Recompile and review hashes after changing GLSL.

With a prepared toolchain, rebuild just the HDR shader with `.\local\fsr\glslang.exe -V native/ports/hdr.comp -o local/fsr/hdr.comp.spv`. Compare its SHA-256 with `tools/ports.py`. During a windowed HDR probe, `KIRIKAE_PRESENT_DUMP` saves paper-white-relative SDR previews and logs the maximum RGB channel in nits, the count of pixels above paper white and the checker levels during calibration. Use the linear measurements when assessing clipping. Guest frame dumps remain SDR.

## Boot checks

```powershell
python tools\native.py probe first --seconds 60
python tools\native.py build --profile local\checks\first\cache\three-hopes.profile
python tools\native.py probe second --seconds 65 --window --buttons "19:A,26:PLUS,32:A,37:PLUS,42:A,46:DOWN,51:UP"
python tools\native.py build --profile local\checks\first\cache\three-hopes.profile --profile local\checks\second\cache\three-hopes.profile
python tools\native.py probe third --seconds 66 --window --buttons "17:A,22:A,27:PLUS,33:PLUS,39:A,45:DOWN,50:UP,55:DOWN,60:UP"
```

The first unprofiled build may spend the full check on a black screen while processing assets in the fallback interpreter. Check the log and the profile even if the frame check exits 1. Startup improved dramatically when the first profile was compiled. Repeat `--profile` to retain earlier targets. Timing varies; the button script cannot guarantee a particular menu selection.

Use a new label per check. Only supply a profile if one was produced by the matching game build. `probe` mutes output and gives the game an isolated save directory under `local/checks/<label>`. It captures frames and counters for local inspection, then terminates the test process at the time limit. Avoid using this mode for real saves. `--window` exercises the Vulkan swapchain. `--buttons "15:A,20:PLUS"` injects timed gamepad presses inside the guest only. `--serial` changes thread scheduling for diagnosis. `--trace` can write very large IPC logs. Check the images and user interaction: the presence of a frame counter alone cannot validate boot.

## Isolated campaign saves

For a JKSV backup, keep the original ZIP read-only during tests. Use a fresh `RECOMPLAUNCHER_DATA` folder and copy only the game's `UserData` and `SlotData*` files to the test account under `saves/010071f0143ea000/`. Leave `.nx_save_meta.bin` in the archive. Check all four file hashes against the archive before launching. The game writes to `UserData` even without a manual save. Never point the test process at the source backup or the usual play directory. Confirm the expected route, chapter and location in Load before continuing.

## Tutorial regression check

Use a separate data directory for every test. To replay an autosave, copy its **saves** directory into the test data directory before launching. In a windowed test, compare the actual swapchain captures (`KIRIKAE_PRESENT_DUMP` pointing to an existing folder) with the 1920×1080 guest captures. For ultrawide, verify the sides of the battlefield, the minimap, portraits, text shadows and the tutorial images. For AMD FSR, check the log for the pre-HUD EASU and RCAS dimensions during battle. `KIRIKAE_STATS=1` logs scene viewport changes. To check Vulkan calls, install compatible Khronos validation layers in a development environment and set `KIRIKAE_VK_VALIDATION=1` for the test process only. Inspect validation messages even when the game's own skipped-draw count is zero.

The following timed sequence reached both form selections, movement, camera rotation and combat on the reference machine. Timing depends on load and shader compilation. Headless probes accept valid supplied names; windowed probes require interaction with both name dialogs. Check the captures for visible models, a moving player marker and rising hit and K.O. counts. `--gpu-frame N` logs one frame of GPU commands; `--targets N` dumps intermediate targets every N frames and can consume substantial disk space.

```powershell
$buttons = ((7..147 | ForEach-Object {
    if ($_ -in 28,31,34,37) { "${_}:PLUS" }
    elseif ($_ -lt 42 -or $_ -gt 52) { "${_}:A" }
}) + @('140-152:LUP','153-159:RRIGHT','160-166:LUP') + (166..215 | ForEach-Object {
    if ($_ % 4 -eq 0) { "${_}:A" } else { "${_}:Y" }
})) -join ','
python tools\native.py probe tutorial-test --seconds 219 --interval 30 --buttons $buttons
```
