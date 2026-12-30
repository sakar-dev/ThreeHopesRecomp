# Fire Emblem Warriors: Three Hopes — local Windows x64 build

**Private developer build for the supplied 1.0.1 extraction (update v65536).** Tests covered character selection, name entry, loading a copy of a tutorial autosave, movement, camera controls, attacks and both initial combat arts. Later missions, complete playthroughs and physical controller coverage remain unverified.

## Play locally

Double-click **Play Three Hopes.lnk** in this folder, or run `.\local\native\three-hopes.exe`. Keep the adjacent DLLs and `local\input\romfs.bin` in place. Allow time for the first loading screen. Confirm creation of user data on first launch. The shortcut uses an absolute path, so recreate it if you move the project.

| Action | Keyboard |
|---|---|
| Confirm / Switch A | Space or Z |
| Back / Switch B | X |
| Regular attack / Switch Y | V |
| Strong attack / Switch X | C |
| Left stick | Arrows or WASD |
| Right stick | I, J, K, L |
| L / R | E / U |
| ZL / ZR | Q / O |
| Stick clicks | Left Shift / M |
| D-pad | T, F, G, H (up, left, down, right) |
| Plus / Minus | Enter / Backspace |
| Recomp settings | F1 or Plus + Minus together |

## Graphics settings

Press **F1** or **Plus + Minus** together to pause and open **Settings → Video**. Use the D-pad, left stick or arrow keys. Up/down selects a row and left/right changes its value. **A / Enter** applies and saves to `recompdata\settings.ini`. **B / Escape / F1** resumes without saving. Button names follow Switch positions. If a saved mode is unusable, close the game and move `settings.ini` out of the data directory to restore the defaults.

- **Screen mode:** Windowed, Borderless Fullscreen or Fullscreen. Fullscreen requests an exclusive mode at the current monitor dimensions and falls back to borderless if the preliminary Windows check fails. A 16:9 scene on a 21:9 monitor has side bars even when the window fills the monitor.
- **Anisotropic filtering** (previously **Texture filtering**): Game default, 2×, 4×, 8× or 16×. This can sharpen mipmapped textures viewed at an angle, especially roads. Existing settings carry over.
- **Anti-aliasing** (candidate): Off by default. Low, High and FXAA smooth high-contrast edges on recognized scene enlargement passes before the HUD. FXAA varies its sampling span with local contrast. These are renderer filters, independent of the game's internal settings.
- **Shadow resolution:** Game default, High (3072 px) or Ultra (4096 px) on the long edge of the main shadow map. The game controls shadow distance and which objects cast shadows. The separate 512 px character map keeps its original size.
- **Shadow filtering:** Game default or Soft. Soft averages five comparisons on the main shadow map to smooth edges. Both shadow settings take effect when you choose **Apply** and resume gameplay. No restart is required. Look for changes at the edge of a sunlit patch or fence shadow.
- **Show FPS:** None (default), or left, center or right along the top or bottom of the window. Choose **Apply** to update immediately. The overlay hides during F1 and HDR calibration.
- **FPS detail:** FPS only shows the last second’s presentation rate. FPS + graph adds average frame time and a ten-second frame-time graph with minimum and maximum instantaneous FPS. System summary adds system CPU and physical RAM usage and the game's busiest GPU engine. Full details adds 1% low FPS (based on the slowest 1% of frame times), peak frame time and the game's dedicated GPU memory use. Windows counters show `--` while warming up or when unavailable.
- **HDR** (experimental, off by default): Turn on HDR in Windows for the monitor running the game, then choose **F1 → Video → HDR → On**. Requires a Vulkan scRGB swapchain. The game falls back to SDR if Windows HDR or the required format is unavailable. Recognized gameplay scenes use the floating-point lighting buffer to expand highlights. Menus and movies use the paper-white level.
- **Calibrate HDR:** With HDR On, select this row and press **A / Enter**. Use **← / →** to adjust and **A / Enter** to advance. Start at **400 nits peak, 160 nits paper white, shadow detail 0**.
  1. **Peak brightness:** Increase the value until the white squares blend together. If you can always see the pattern, use the display’s rated peak or the Windows estimate.
  2. **Paper white:** Choose a comfortable white for text and menus in your usual room lighting.
  3. **Shadow detail:** Press **←** until the box looks solid black. At **−10** all squares are black. Press **→** one step at a time and stop as soon as you can see the squares. If the box still looks black at **+10**, leave it at **0** until you can retest in dimmer lighting.

  Choose **Keep**, then **Apply** in Video to save. **B / Escape** inside calibration discards those adjustments. Calibration is shared across monitors; revisit it after moving the game.
- **Render resolution:** Game default, 1920×1080, 2560×1440, 3840×2160, 2560×1080, 3440×1440, 3840×1600 or 5120×2160. Windowed mode fits the window to the monitor. Experimental ultrawide widens the 3D view and centers the HUD. The renderer retains the selected resolution for recognized FSR output, HUD composition and presentation. Earlier effects can still pass through lower-resolution guest surfaces. The battle menu and tutorials keep the frozen world wide while text stays centered. Standalone menus and movies can retain side bars.
- **Dynamic resolution:** Game default follows the changing scene dimensions. None uses a fixed size for recognized 3D geometry. AMD FSR 1.0 uses the game's variable-resolution color image for spatial upscaling and sharpening before the HUD on supported passes. NVIDIA DLSS is unavailable; the renderer lacks validated motion vectors, camera jitter and matching depth data. Its entry cannot be applied.

## Input and data

**Name entry** (candidate): The on-screen keyboard starts with the suggested name selected. Navigate with the D-pad or left stick. A selects a key, B deletes, X changes case, Y inserts a space, Plus confirms and Minus cancels. A physical keyboard also works: type directly, use Backspace to delete, Enter to confirm or Escape to cancel. The game supplies the length limits. Existing saves keep their names.

**Controller layout:** SDL3 reads the active gamepad when the game window has focus. Press a button to switch pads after reconnecting. Buttons use Switch Pro positions:

| Position | Switch | Xbox | PlayStation |
|---|---|---|---|
| Right / confirm | A | B | Circle |
| Bottom / back | B | A | Cross |
| Left / regular attack | Y | X | Square |
| Top / strong attack | X | Y | Triangle |
| Left / right shoulder | L / R | LB / RB | L1 / R1 |
| Left / right trigger | ZL / ZR | LT / RT | L2 / R2 |
| Menu buttons | − / + | Back or View / Start or Menu | Select, Share or Create / Start or Options |

Both sticks, stick clicks and D-pad retain their physical positions. The system Guide button stays with Windows. Target devices include Xbox 360, One and Series, Switch and Switch 2 Pro, paired Joy-Con, DualShock 3/4 and DualSense. The Windows build detected a DualSense Edge; physical button testing across hardware, transport types and reconnects remains outstanding. Driver support varies, particularly for older PlayStation pads.

Normal launches use `local\native\recompdata\saves` and `local\native\recompdata\cache`. `RECOMPLAUNCHER_DATA` overrides the data root. All probes used separate data folders. There is no demo save import or cross-title save access. Back up your own saves before experimenting.

**Keep the executable and all derived files private.** The program contains code from your copy. See [credits and restrictions](NOTICES.md) and [developer build instructions](BUILD-WINDOWS.md). No package or RecompLauncher catalog entry has been published.

## Campaign and tutorial checks

The tutorial terrain regression at 3840×2160 with game dynamic resolution came from a five-layer image used as a single color attachment. The depth prepass rendered at 2880×1620 while the color pass fell back to 1440×810. Both now use the same scale. A fixed-camera comparison of 24 frames per build (guest frames 2173–2449, step 12) measured the fraction of the patch `(20,410)–(820,710)` with luminance below 16. The median dropped from 17.07% to 0.06%. This check covers the ground in the opening battle; black impact effects need separate testing.

Adjacent indexed foliage draws can share one Vulkan draw using an instance-rate stream. A new register write outside the draw sequence, a changed index range or a pushbuffer boundary ends the batch. `HOPES_SINGLE_DRAWS=1` disables batching for comparisons. `HOPES_FRAME_TIMES=1` reports frame-time percentiles over 180 presentations without turning on guest instruction profiling. The guest clock and swap interval are unchanged.

The renderer retains the scaled color and depth images after resolving them for texture reads. A subsequent pass can reuse the full-resolution data only if the source, destination, write stamp and both viewport sizes match. Destroying either image invalidates the entry. This avoids progressive darkening and blur when soldiers pass the camera by the wooden fence. In a stationary 480×300 crop, 20 of 68 captures in the earlier run fell below 0.9 mean absolute luminance difference from a quarter-size downsample enlarged back to the crop size. The revised run had zero such captures out of 153. This threshold is specific to this view.

### 4K opening battle measurements

Windowed, 3840×2160 render setting, game dynamic resolution, RTX 4070 Ti SUPER. The benchmark stops PNG capture before the measured interval and leaves guest profiling off. Each row uses all complete 180-frame windows after capture. Frame times are the median of each window's percentile. The runs cover different numbers of frames because each process runs for 103 seconds.

| Build | Frames | Mean fps | p50 ms | p95 ms | p99 ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Baseline (`perf4`) | 900 | 28.46 | 34.45 | 38.61 | 50.38 |
| Terrain fix and foliage batching (`perf5`, before color reuse) | 2,340 | 54.03 | 17.26 | 20.27 | 36.89 |

The 60 Hz interval is 16.67 ms. This stationary view does not establish sustained 60 fps or predict performance in crowds. The active battle check (`melee9`) reached 153 hits, 48 K.O.s and the Myrmidon class action tutorial. Its capture-free tail includes the tutorial panel, so it cannot establish an active combat average. The movement prompt to gate torch took 5.85 seconds in both `melee1` and `fence1` (240 and 228 presentations respectively). These checks use screenshot timestamps sampled every 12 presentations.

The profiled build (`play23`) ran at 2560×1080 with FSR and muted sound. Grounder and Wrath Strike consumed 10 durability each. After a defeat, Restart from Checkpoint restored the Captain encounter. Repeating the attacks reached Item Drops, mission success and the message confirming that the stronghold gates opened. At 660 seconds the renderer reported 29,790,726 draws and 92,544 dispatches with zero skips. The counters include draws with placeholder textures. Dark impacts and occasional incomplete ultrawide fades still need investigation.

In `camp4` at fixed 2560×1440, Vulkan synchronization validation reported no errors during camp and War Map navigation. In `video4`, launching with saved borderless settings produced a 3440×1440 Vulkan swapchain. Windows reported both client and outer dimensions of 3440×1440 at (0,0). Exclusive mode fell back to borderless on the inactive test desktop. Actual exclusive display switching and the largest render sizes remain unverified.

The `padvideo` test used scripted controller input under synchronization validation. It opened the Video menu, selected borderless and 16× filtering, applied, then reopened and cancelled another change. The presentation count stayed at 703 for 4.98 seconds. `videoCombat` applied those settings during movement, resumed and reached combat. Three long stereo streams advanced throughout the sampled tutorial sections. The probe ran muted and did not reach the Byleth fight.

A private JKSV backup loaded from an isolated data folder. File 2 was a Scarlet Blaze final-chapter camp save. Testing included walking around camp, talking to Monica, opening Unit Information, viewing the War Map for The Defense of Garreg Mach and returning to camp. The original ZIP and normal PC saves were kept separate. Finishing the chapter and importing other save versions remain untested.

Initial shader compilation can cause a noticeable pause, particularly the first time an effect appears. The runtime compiles graphics pipelines synchronously to avoid omitting first-use draws. In a separate timed test, many textures loaded together were being rechecked on the same frame every 30 presentations. Spreading their initial checks and processing whole words in the texture checksum reduced frames taking at least 40 ms from 47 to 5 after frame 1400. This test used timed inputs without scene recognition. It does not establish a combat frame rate or resolve all transition stalls.

REV9 audio now handles the game's stereo auxiliary buffers on mixes 13–16, in addition to mono dialogue on mixes 10–12. In a muted diagnostic run (`stereo1`), the two battle streams each returned 12,177 blocks after the initial four-block delay. Their peak levels matched the corresponding input blocks. This measures buffer continuity; listening tests and the later Byleth transition remain outstanding.

The compatibility changes include bounds on translated shader loops and workgroup synchronization. Earlier builds experienced NVIDIA driver errors during gameplay. A successful test does not rule out future device loss. Save before long sessions.

The audio renderer processes the game's dialogue effects and uses a shorter output queue. Recorded voice timing showed gaps between utterances in the sampled scenes. Whether the short fade on dialogue advance matches the Switch remains unverified.

The renderer now copies the latest framebuffer contents when a point copy reads an sRGB surface as ordinary RGBA. Earlier builds copied a blank surface, obscuring the scene beneath working menus, dialogue and HUD elements. The local adaptation also handles the encountered Maxwell TLD.LZ mode, large texel buffers and writable 3D textures.

On the RTX 4070 Ti SUPER, a muted 219-second headless Vulkan test (`local/checks/form7`) reached the main mission and the Myrmidon class action tutorial. Scripted attacks reached 396 hits and 46 K.O.s. The 190- and 200-second samples averaged 20.5 and 22.3 fps respectively, with frame capture enabled. Some draws still report unsupported texture bindings during loading.

A separate 1280×720 windowed run (`local/checks/win8`) changed both names in the Windows dialogs. The in-game confirmations and test autosave contained “Rowan” and “Aster”. This run reached 315 hits and 33 K.O.s. Frame rates varied: the last two ten-second samples were 21.0 and 9.7 fps, with another probe running during the latter interval. These probes used disposable saves and scripted inputs. See the private captures in `local/checks/tutorial-verification.jpg`.

## Original boot verification

Kirikae and its Cranelift backend compiled 122,782 functions after two rounds of profile-guided compilation. The runtime implements Switch services, input, GPU and file access and retains an interpreter for undiscovered paths. The final 66-second windowed check reached the main menu, opened New Game and changed the difficulty selection using timed guest input. The program reported zero interpreted instructions through the 40-second sample, then 1,623,040 cumulatively at 60 seconds. These counters do not establish coverage outside the test.

The test used an RTX 4070 Ti SUPER and a 1280×720 Vulkan swapchain. It presented 2,528 frames in the first 60 seconds. Two platform services (`ICommonStateGetter` command 900 and `IParentalControlService` command 1) reported stub responses. Audio was muted, and the test stopped at its time limit. Local reports and frames are under `local\checks\final`. Do not distribute them.

## Separate Go routine tests

The original Go prototype executes 14 isolated leaf routines. Three entries contain identical arithmetic. It matched ARM64 emulation for 10,106 return-value comparisons.

From this folder in PowerShell:

```powershell
.\local\v65536\routines.exe 0xb9d10 0x54 1
```

Expected result: `4`. At entry `0xb9d10`, the routine finds the zero-based position of the requested set bit in the low byte. `0x54` has bits 2, 4 and 6 set, and index 1 selects the second one. An out-of-range index returns `4294967295`. This describes observed arithmetic; its gameplay role is unknown.

### Rebuild the isolated tests from an extracted copy

The supplied folder contained two NSPs labeled `010071F0143EA000` (base, v0) and `010071F0143EA800` (update, v65536). Local file sizes, PFS0 entry counts and SHA-256 fingerprints are in `local\packages.json`. The title IDs and versions come from filenames. The fingerprints identify these particular files; they do not authenticate their contents.

The supplied extraction includes update v65536. `control.nacp` reports 1.0.1 and `main.npdm` reports program ID `010071F0143EA000`. `prepare` reads those fields, requires all 12 segment hashes to pass across `main`, `rtld`, `subsdk0` and `sdk`, and checks `main`'s decompressed `.text` against the reviewed SHA-256 before applying addresses. It counts RomFS files and their sizes without copying or validating asset contents. The local inventory contains 1,770 files totaling 14,346,122,964 bytes.

Use Go as described below. To rebuild from the same local source, use a fresh output directory:

```powershell
$game = (Get-Content -Raw .\local\v65536\profile.json | ConvertFrom-Json).Root
$out = "local\run-$([guid]::NewGuid())"
.\build\hopes.exe prepare "$game" "$out"
go build -trimpath -o "$out\routines.exe" "$out\routines.go"
& "$out\routines.exe" 0xb9d10 0x54 1
```

For a fresh checkout, create `local` and set `$game` directly to the folder containing `exefs`, `control.nacp` and `romfs`. Keep `local` private: it contains absolute paths and generated game code. The CLI only reads extracted modules. It does not apply updates or use keys.

### Independent comparison

`tools/compare.py` uses Python 3.11, `unicorn==2.1.4` and `lz4==4.4.4` for testing only. Run `python tools/compare.py "$out"` on a trusted build. It reads and decompresses the original `main` independently, resets ARM64 state between cases, limits execution to 512 instructions per case and checks that each invocation returns. It sends matching inputs to `routines.exe --batch` and records successful comparisons in `comparison.json` with both build fingerprints. Tests include boundary values, seeded random inputs and all 256 low-byte masks at indices 0–9. Only X0 is compared. No hardware comparison or whole-game validation has been performed.

## Go prototype build and test

Use Go 1.24 or newer. On this machine the tested toolchain was Go 1.27.5 at `$env:TEMP\opencode\go\bin\go.exe`. If needed, set `$env:Path = "$env:TEMP\opencode\go\bin;$env:Path"` in the current PowerShell session.

```powershell
go mod verify
go vet ./...
go test -count=1 ./...
go build -trimpath -o build\hopes.exe .
```

To regenerate the demo in a fresh temporary directory:

```powershell
$demo = New-Item -ItemType Directory -Path (Join-Path $env:TEMP ([guid]::NewGuid().ToString()))
.\build\hopes.exe sample "$demo\sample.nso"
.\build\hopes.exe lift "$demo\sample.nso" 0 "$demo\sum.go"
go build -trimpath -o "$demo\sum.exe" "$demo\sum.go"
& "$demo\sum.exe" 100000
```

Expected result: `5000050000`. Both `sample` and `lift` refuse to overwrite files. Tests build and run two native programs and exercise malformed inputs, unsupported instructions, branches, register widths and arithmetic wraparound.

## Go prototype translation limits

- The [NSO0 reader](https://switchbrew.org/wiki/NSO0) accepts ordered raw and LZ4 segments up to 256 MiB each. It checks segment hashes when required by the header and retains only `.text`.
- `lift` follows direct control flow for up to 4,096 reachable instructions. It handles selected integer moves, arithmetic, multiplication, logical masks, shifts, flag comparisons, conditional selects, branches and `RET X30`. Unsupported reachable instructions stop translation with an address and instruction word.
- The generated program accepts up to eight unsigned integers in X0–X7, initializes other registers to zero and prints X0 on return. There is no stack, caller state or memory model. Only use functions compatible with these assumptions.
