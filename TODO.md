# Project Tracker: Fire Emblem Three Hopes Recomp

## Phase 0: Rendering, stability and testing
- [ ] First camp after mission 2: compare Alois's purple-blue model with his portrait and nearby characters. Check compressed mip chain refresh after scene changes and measure frame times with the additional checks.
- [x] Restore the projected character shadow mask in deferred lighting and verify live High, Ultra and Soft selection. See [graphics quality investigation](GRAPHICS-QUALITY.md#character-shadow-investigation).
- [ ] Reproduce the post-mission cutscene abort and match the original `recompdata/cache/panic.log` message to the service request. The old dump only identifies the abort at SVC 0x21.
- [ ] Reproduce the rectangular face texture covering Arval at “Oh good, you're awake” in the void. Compare first-use UI texture hashes and CPU mappings against the intact “Hey, wake up” portrait (`fields1`, frame 2761). Verify before marking fixed.
- [x] Integrate a pausing Video menu, borderless monitor sizing and optional anisotropic filtering.
- [ ] Verify exclusive mode on an active desktop and test controller navigation on physical hardware.
- [ ] Reproduce Fields Path yellow shimmer near Captain Berling and correlate mission freezes with pipeline timings.
  - [x] Locate an earlier example in the tutorial: `play23/present/present011461.png`, right edge behind Mercenary Captain fight, 164 K.O.s. Larger patches appear on the north ridge near Byleth's arrival and Captain Berling's death.
  - [ ] Use `NORTH_TEST=500` with the private pixel trace to identify the first affected draw. Compare depth, terrain and floating-point lighting before interpreting yellow output.
- [ ] Test on-screen input for both names, cancellation, and controller release in a fresh disposable save.
- [ ] Verify both AA strengths under synchronization validation and compare performance with Off.
- [ ] Track enemies crossing the original 16:9 boundary. Compare indexed draw submission with adjusted scissor bounds to distinguish guest visibility decisions from raster clipping.
- [x] Add opt-in Windows scRGB output and peak, paper-white and shadow calibration. Check floating-point output in camp and combat. See [HDR measurements](GRAPHICS-QUALITY.md#hdr-on-windows).
- [ ] Check HDR on a physical display with Windows HDR toggled during play, verify moving between HDR and SDR monitors and compare daylight, fades and translucent HUD elements. Trace the existing yellow patches separately from HDR.
- [ ] Identify contributing SSAO and indirect lighting passes. Follow the creation parameters for reflective shadow maps and light propagation volumes before testing any overrides. See [lighting investigation](GRAPHICS-QUALITY.md#ambient-occlusion-and-indirect-lighting).
- [ ] Trace music through the Byleth encounter and subsequent scene changes. Test stream restart and buffer flushing separately.
- [x] Reproduce and correct striped ground at 3840×2160 with game dynamic resolution. Compared native and scaled captures at the same camera.
- [ ] Diagnose black flashes, metallic highlights, incomplete ultrawide transitions and texture fallbacks.
  - [ ] Trace the yellow-green patches during the Kostas escape mission. Exclude yellow menu highlights from detection and capture an affected gameplay frame before attributing the issue to a shader.
  - [ ] Check intermediate post-processing resolution separately from final HUD composition. Compare identical camera positions in Game default, None and FSR.
- [ ] Retest GPU device loss during both combat arts and extended battles under synchronization validation.
- [ ] Target stable 60 fps or better in combat and camp. Record frame-time percentiles without capture overhead. Compare mission timer, animation duration and audio against wall time; preserve game speed.
- [ ] Extend checkpoint automation and screenshot comparisons; assess full save-state feasibility.

## 🟢 Phase 1: Core Mechanics & Verification
- [ ] **Campaign Verification**
    - [ ] Dialogue Branching Logic
    - [ ] Mission Flag Persistence
    - [ ] Dynamic World Events
    - [ ] Complete missions and verify flags and rewards after save/reload on disposable copies.
- [ ] **Audio Engine**
    - [x] Support REV9 stereo stream auxiliary buffers and verify four-block latency in tutorial combat.
    - [ ] Voice & Music Track Mixing
    - [ ] Synchronization (Voice/Subtitles)
    - [ ] Dialogue skips, cutscene sync and sustained effects playback
    - [ ] Multi-device Output Support
- [ ] **Input & UX**
    - [x] SDL physical-position mapping
    - [ ] Test physical Xbox 360/One/Series, Switch/2, PS3/4 and DualSense controllers
    - [ ] Save System Polish

## 🟡 Phase 2: Performance & Optimization
- [ ] **Feature Tagging System**
    - [ ] Implement `[HW_REQ]` tags in source code
    - [ ] Establish Hardware Capability Detection at launch
- [ ] **JIT/AOT Optimization**
    - [ ] Hot-path Identification (Cranelift Profiling)
    - [ ] Target zero interpreter use on verified routes; retain fallback for unknown paths.
- [ ] **Renderer Efficiency**
    - [x] Spread the first texture source checks to reduce periodic stalls after a scene load.
    - [x] Batch adjacent indexed foliage instances with a shared vertex layout.
    - [ ] Profile remaining draw costs during large battles and in camp.
    - [ ] Shader Management Optimization
- [ ] **Memory Management**
    - [ ] Track peak working set, commit and VRAM separately. Below 4 GB RAM is a stretch goal.

## 🔵 Phase 3: Hardware & Compatibility
- [ ] **Legacy Support**
    - [ ] Early 2010s CPU Support (Intel 1st-3rd Gen / AMD Phenom)
    - [ ] Portable Cranelift CPU baseline and Vulkan 1.3 capability checks. Scope other backends separately.
    - [ ] Tiered Feature Degradation (FSR/DLSS fallbacks)
- [ ] **Distribution**
    - [ ] Documentation Updates
    - [ ] Final Testing Suite
    - [ ] Verify clean setup with user-supplied files, dependency notices and RecompLauncher compliance.

## 📝 Notes
- **Strategy:** High-fidelity default. Tag features that require extra work for older hardware rather than cutting quality upfront.
- **Order:** Rendering and stability, campaign and saves, audio, further optimization, compatibility, distribution.
