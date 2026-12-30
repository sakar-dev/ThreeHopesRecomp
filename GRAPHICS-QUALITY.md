# Graphics quality investigation — 1.0.1

## Shadows

The `art7`, `art10` and `form4` Vulkan traces show depth writes to the same
2048 × 2048 D16 image that later feeds a linear comparison sampler. The two
viewports are 2046 × 1022, centered at (1024, 512) and (1024, 1534), with
slightly smaller scissors. Preserve their borders when changing resolution.
The raw `art10` depth image contains the projected fence and terrain.
The current 1920 × 1080 scene scaling rule excludes this atlas. Increasing
the display resolution therefore leaves its texel density unchanged.

The captures also include a 512 × 512 × 4 D32 comparison binding. Binding
alone does not prove four active lights or four cascades. Check depth writes
and actual reads per layer in battle before modifying it. Exclude 1 × 1
fallbacks and unrelated depth images.

The initial renderer swapped the constant and slope terms of polygon offset.
The [Maxwell B register specification](https://github.com/NVIDIA/open-gpu-doc/blob/master/classes/3d/clb197.h)
places slope at byte offset `0x156c`, constant at `0x15bc`, and clamp at
`0x187c`. All 59 logged D16 state records in `art7` had slope 1 and constant
196.605. The candidate corrects the register order and retains the existing
constant conversion. Compare contact shadows on feet, fences and sloped ground
against the old build before changing the conversion or filtering.

### Candidate control

`shadowForm1` and `shadowForm2` confirmed both rendering and sampling of the
4096² and 3072² D16 atlases at form selection with Soft enabled. Vulkan synchronization validation reported
no errors. The silhouette behind the selected model also appears at Game default.
`atlasTrace1` found a separate 1024 × 2048 D16 map at comparison bindings 8
and 12 in first camp and tutorial battle. Preserve its proportions: High uses
1536 × 3072 (9 MiB) and Ultra uses 2048 × 4096 (16 MiB). Both scenes also
bind a four-layer 512² D32 image. The resolution setting leaves it unchanged.
`atlasTrace2Camp` and `atlasTrace2Battle` confirmed sampling the rendered
2048 × 4096 Ultra atlas with Soft selected and no Vulkan validation errors.

| Shadow resolution | D16 atlas | Raw storage | Relative texel count |
|---|---:|---:|---:|
| Game default | 2048² in the sample | 8 MiB | 1× |
| High | 3072² | 18 MiB | 2.25× |
| Ultra | 4096² | 32 MiB | 4× |

These are proposed sizes, not recovered presets. If the guest copy remains
allocated, add its 8 MiB to the host allocation. Texel counts are not frame-time
estimates. Scale depth rasterization, clears, viewports and scissors together;
sample the higher-resolution attachment directly. Verify normalized sampling,
filter offsets, atlas seams, bias and guest readback. Raising resolution alone
cannot restore casters omitted by game visibility decisions.

### Character shadow investigation

The 1.0.1 lighting pass at `101d84d30` samples both a flat depth texture
at handle 8 and a depth array at handle 12. In an offline translation of
the captured shader, Game default emitted eight depth comparison operations
and Soft emitted twelve. The extra four comparisons surround the one flat
sample. The other seven instructions sample the array. These counts describe
the compiled shader; branches determine which samples run per pixel.
The current resolution and filtering options leave array sampling unchanged.

The shader cache includes the filter choice and the atlas lookup checks
the selected resolution at a depth clear. Rendering-only changes now
publish during the F1 pause. `casterLive` switched from default to High
at frame 2776, Ultra at 2965 and Soft at 3153. The renderer sampled the
1536 × 3072 and 2048 × 4096 maps and selected the 38,398-word Soft shader
on resume. `casterCold` started with Ultra and Soft and had the same map
dimensions and shader length. Neither setting requires a restart.

In `casterA` and `casterB` the 512² depth image contained the player
silhouette. The sampled camp draws used layer offset zero, count one
and pitch 0x40000. The other three layers of the array were empty. In
the battle capture, the shadow from both boots was already visible in
the separate RGBA8 target at `270136000`. Changing the bias did not
address the loss of this mask between passes.

The lighting pass reads five RGBA8 layers starting at `26e7e6000` with
a stride of `870000` hex. The initial texture upload could allocate all
five layers before the renderer wrote the individual targets. Later
sampling then skipped gathering the separate writes because the base
image already had enough layers. In both `lightPath` captures layer 3
was entirely zero. The packed three-layer lighting array in `art10`
also missed a write to layer 1. Both arrays now use the renderer's
stamp-based gather path, resolving pending scaled attachments first.
In `fixedFight` frame 2401, layer 3 matched all 8,294,400 bytes of the
shadow source. The character's shadow returned in the final color image.

## HDR on Windows

The 1.0.1 camp and tutorial traces show the final color pass (`101d94030` /
`101da4730`) reading R11G11B10 float lighting at binding 8 plus a separate
480 × 270 input. At frame 2801, sampling every thirteenth texel and excluding
zeros gave a median maximum channel of 0.000036 in `lightPathCamp` and
0.000034 in `lightPath2Fight`. In `art10` frame 2011 it was 3.59. A fixed
multiplier on that buffer would give very different exposures.

The compute pass keeps the game's grade. An sRGB view decodes the final
frame to linear RGB. The renderer checks the scene destination, image write
stamps and the pre-HUD copy or upscaler output. A color difference against
that reference attenuates expansion over the HUD. Local contrast in the
float lighting buffer controls highlight headroom; large uniform whites get
at most half a paper white of extra brightness. This is a reconstruction:
the mask can miss a HUD pixel that matches the underlying scene, and the
original grade can still clip colors. Unmatched frames use paper white.

With the 400/160 defaults, a uniform scene white reaches 240 nits. A small
white highlight reaching four times the local average can use all 400.
The reference comparison uses the maximum absolute linear RGB difference,
with full expansion below 0.008 and none at or above 0.065. These are
renderer choices, independent of the game’s own exposure controls.

DXGI checks the output containing the window. With Windows HDR enabled,
the renderer uses `R16G16B16A16_SFLOAT` / `EXTENDED_SRGB_LINEAR_EXT` when
available. Linear scRGB 1.0 represents 80 nits. Peak calibration compares
the selection against a 30% brighter reference; only this test deliberately
exceeds peak. Paper white is a uniform patch. Display tone mapping can
obscure the clipping threshold.

The shadow pattern compares black with the first nonzero sRGB code (1/255).
For slider value `s`, let `x = s/10`. The gain on that shade is `(1+x)²`
at and below neutral, and `2^(3x)` above it. At 160 nits paper white this
gives 0 nits at −10, about 0.049 at 0 and 0.389 at +10. Both squares are
black at −10. Choose the first step where the pattern becomes visible.
The surrounding menu stays fixed at 15% of its normal linear brightness
on this page. Only the pattern responds to the shadow slider.

Gameplay uses the same gain on that first shade. The offset tapers to zero
at 0.035 linear intensity, using the brightest channel to scale RGB together.
Black stays zero. The neutral setting preserves the original shadow values.

### Repeating the checks

Use separate test data directories and copies of the saves. In the first
camp face the cart and illuminated tent; inspect the brazier, cloth, name
labels and map. In the Crossed Roads tutorial move to the first melee near
the wooden fence. Compare sparks and sword trails with the attack prompts,
portraits and hit counter. Capture normal gameplay as well as the transition
to the class-action tutorial. The yellow pools in `hdrAFight` frame 1381
are visible in the guest SDR capture before HDR processing.

Use `KIRIKAE_STATS=1` and `KIRIKAE_PRESENT_DUMP` for the check. A nonzero
`scene` entry reports the sampled lighting rectangle and reference image
size. The `scRGB sample` log reports the largest RGB component in nits
after the swapchain blit. A saturated blue channel at 400 nits has lower
photometric luminance than a neutral white at the same value. These checks
measure the signal sent to Windows. Panel brightness, black level and
tone mapping still need visual calibration.

The original `hdrMenuC` run (1280 × 720 window) measured the two test tiles at 400 and 520
nits, then 425 and 552.5 nits after one step. Paper white advanced from
160 to 170. The previous shadow test used sRGB code 6/255 with ±1 stop
of adjustment. Even at −10 the lighter squares still reached about 0.15
nits at the default white. Apply persisted the edits. Reopening, changing the
peak and cancelling left the saved values intact. The game stayed on the
same frame throughout each pause.

In `hdrCFight` the 2560 × 1440 FSR + FXAA approach to the first encounter
produced three matched gameplay samples with peak channels of 374.69,
355.62 and 331.25 nits. The 58 unmatched frames sampled during startup,
loading and the mission panel stayed at or below the selected 160-nit
paper white. Synchronization validation reported no errors. The replay
stopped at the mission prompt; use the separate melee run for attacks.

`hdrMelee` reached 52 K.O.s in the same fight at 2560 × 1440 with FSR
and FXAA. With validation off, 32 matched scene samples peaked at 398.44
nits on the sword swing at presentation 2881. All 35 unmatched samples
stayed within 160 nits. The earlier `hdrAFight` run reached 56 K.O.s with
synchronization validation enabled and no reported errors, before the
reduction in broad highlight brightness.

`hdrLateCamp` loaded a disposable copy of Scarlet Blaze, File 2, Final
Chapter, A Path Forward. The 3440 × 1440 view faces the torch through
the open doorway by Monica. With Game default scaling and no additional
AA, all 15 scene samples from 2100 through 2940 matched the pre-HUD
reference. The median frame peak was 299.38 nits and the maximum was
348.12. All 34 startup and loading samples stayed at or below 160 nits.
The archive and all four files in the source snapshot were verified after
testing. This run used captures with validation off.

## Ambient occlusion and indirect lighting

The 1.0.1 executable registers `SSAOQuality`, `SSAOResolution`,
`SSAORayNum`, `SSAOStepNum` and blur controls together at `0x64ee8c`–
`0x64ef64`. `SSAO`, `ApplySSAO` and `ApplySSAOPass` also have references.
For dynamic indirect lighting there are light propagation volume (LPV)
injection and propagation names, `LPVFlag` next to `RSMClipVolumeSize`,
volume dimensions and iteration count at `0x64f234`–`0x64f27c`, and
reflective shadow map creation parameters. `StaticIllumination`, light
probes and `ShIrradianceVolume` are separate leads for baked lighting.

In both `lightPathCamp` and `lightPath2Fight` at frame 2801 the three
960 × 540 R16F surfaces (`275286000`, `2768e6000`, `276a12000`) each
contained 518,400 zeros at presentation. Shader `101d99f30` reads the
first at two bindings and writes the second. The full-resolution alpha
mask at `270136000` comes from a pass also binding the four-layer D32
shadow image. Neither observation identifies a contributing SSAO pass.
These end-of-frame samples cannot exclude transient data or baked AO.
No verified runtime switch for either effect was found. Before adding
controls, trace the property values at view creation and verify changes
to the actual shading inputs, including reflective shadow maps and volume
updates for LPV. Keep visibility culling separate from ambient occlusion.

### Renderer-provided indirect lighting

F1 → Indirect lighting defaults to Off. With Dynamic resolution set to
None, the renderer snapshots reverse-Z depth from deferred input 16.
`indirect.comp` compares opposing slopes along twelve directions to estimate
contact occlusion, rejecting large depth discontinuities. The optional
screen-space GI variant also samples nearby scene colors for a short-range
bounce approximation. This runs after grading and before AA and UI. It
cannot see hidden or offscreen surfaces and does not activate the engine's
LPV or SSAO controls. Missing or mismatched depth skips the effect.
`lightCamp` recorded both dispatches at 2560 × 1440 and a return to Off
without a restart.

`uwNextLight` uses a larger radius and stronger contact shading. In a
480 × 380 crop of the camp wall, enabling AO changed 24.22% of pixels by
at least five 8-bit luma levels (`lightCamp`: 7.69%). With color bounce
enabled the values were 22.61% and 5.23%. The difference between AO and
AO + screen-space GI is smaller in low-light scenes.

### Ultrawide reconstruction and UI

The projection multiplies clip X by (16/9)/aspect. In the shadow receiver
and deferred shaders, position reconstruction uses the unadjusted X
coordinate and an inverse view-projection matrix. Divide the X column of
the per-draw constant buffer copy by the same factor. In the observed
programs these are c3 words 196–199 (shadow) and 92–95 (lighting).
`uwSample` confirmed identical columns for both shader families as the
camera turned. Never modify the guest's copy or the shadow caster matrix.

Pixel batches use 24-byte vertices; local sprites use 44-byte vertices
and an indexed transform palette. Shift viewport and scissor together
for edge groups and keep centered cards at their original proportions.
Screen fades, dimmers and the radial menu backdrop cover the wide canvas.
`uwNextMenu` exercises loading, the camp HUD, a camera turn and Camp Info.
Anchoring is heuristic; new screens can require additional group rules.

### Character outlines

`art10` draws indexed character meshes into a separate RGBA16F buffer
(`2a8f86000`), then composites it with a six-index quad, shader
`100010730`, texture 8, nearest sampling. `ground5` has a 1440 × 810
outline viewport before the full-size composite. This shader also draws
unrelated images. Match the format, destination lighting pass and full-size
input before rebinding the host image. `lightCamp` verified 2560 × 1440.
FXAA filters the stroke coverage and color separately before blending,
then follows contrast edges in the graded scene. Other AA modes skip the
stroke filter. Smaller particle and bloom buffers remain separate.

### FPS overlay

Left and right positions use the actual pillarbox margin when there is
space for legible text. At 3440 × 1440 with a 16:9 game, each margin is
440 pixels; the graphs occupy 418 pixels plus a 12-pixel inset. Center
positions remain centered. Over gameplay, transfer only the nonempty
pixel runs. A cleared black side bar needs just one rectangular transfer.

## Fixed-resolution investigation

`fixedFightB` (2560 × 1440, None, FXAA) alternated between a 1440 × 810
scene viewport and a 1920 × 1080 composite viewport. The renderer scaled
both to 2560 × 1440 for rasterization, then resolved attachments back to
guest dimensions for texture reads. All 28 nonempty HDR reference samples
reported a 1439 × 809 pre-HUD copy. `fixedCampB` at 3440 × 1440 and the
15 late-camp references in `hdrLateCamp` had the same copy size. The
32 gameplay samples from `hdrMelee` also retained that size under FSR.
These samples show a persistent 75% viewport on each axis; they do not
demonstrate load-dependent changes. The one-pixel difference is already
present in the copy rectangle before the AA dispatch.

The per-view `RenderResolutionRatio` field (1.0.1 main-relative
`0x6649fc`, property offset `0x1428`) stayed at 1.0. The temporary view starts at
`sp+0x380`; the scalar read at `0x1317588` uses `sp+0x1ba4`, then
`0x13178c0` writes the positive, clamped value to view offset `0x1824`.
The width/height calculation at `0x1333d5c` also consumes separate factors
at `0x1848` and `0x184c`. Both measured 0.75. None changes that exact pair
to 1.0 on the recognized view copy. Game default and FSR retain the original
values. The renderer uses host-sized attachments for recognized deferred
and grading passes, then bypasses the old enlargement. `nativeResFight`
logged 2560 × 1440 at the FXAA input. The HDR light reference still uses
1920 × 1080 guest coordinates. Missing attachment versions fall back to
guest data; secondary effects can still use smaller buffers.

## Engine controls worth tracing

The updated `main` contains code or data references to the following names.
Several references are in groups that appear to describe properties. Their
presence does not establish active values, Switch shader availability, or a
working runtime setter. No loose graphics settings file was found in RomFS.

| Priority | Control | Evidence and next check |
|---|---|---|
| 1 | Internal resolution | `RenderResolutionRatio`, `OnCreateRenderResolutionRatio`, `IsEnabledLowResolutionBufferEffect`. Compare the 1440 × 810 scene in a 1920 × 1080 allocation with the requested fixed size. Separately check 960 × 540 and 480 × 270 effects. |
| 2 | Shadow distance and filtering | `ShadowClipDistance`, `ShadowEraseFarStart`, `ShadowEraseFarEnd`, `ShadowSampleNum`, `ShadowMaxSampleRadius`, `ReceiveShadowmapFilter`, `ShadowmapKeyLightResolution`. Trace receiver and caster changes separately. |
| 3 | Model and vegetation detail | `LODDistanceScale`, `PartsLodDistance0/1`, `GrassDisplayMaxNum`, `LODDensityRate`. Check actual mesh changes and CPU submission costs. Keep simulation, enemy counts and AI untouched. |
| 4 | Ambient occlusion | `SSAOResolution`, `SSAOQuality`, `SSAOStepNum`, `SSAORadius`. Identify the contributing pass before attributing any half-resolution mask to SSAO. |
| 5 | Post-processing | `EnableFXAA`, `FXAAQualityLevel`, `EnableBloom`, `EnableDof`, `EnableMotionBlur2`, `TemporalAA3QualityMode`. Verify each pass independently; avoid stacking AA. Temporal names alone establish no working motion vectors. |

For ultrawide edge disappearance, trace `FrustumViewCullingType` and
`UMInitFrustumModelMargin` alongside the camera projection. If an actor's
draws cease at the original boundary, a Vulkan scissor adjustment cannot
recover it. Correct the visibility frustum before offering distance settings.

Benchmark the same camera and save in tutorial combat and camp, with captures
and validation disabled for timings. Record frame-time percentiles, GPU work
and memory, then check visual correctness separately with validation enabled.
