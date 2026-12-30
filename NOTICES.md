# Credits and private build policy

This is an independent compatibility project. Fire Emblem Warriors: Three Hopes, Nintendo Switch and other names identify the software and hardware tested. The project has no affiliation with Nintendo, Intelligent Systems, Koei Tecmo, or RecompLauncher. Their trademarks and game material remain with their respective owners.

## What stays private

- Use only your own legally obtained copy from your console, where local law and the applicable agreements permit this work. The developer build accepts a readable, already updated game folder. It has no key input, decryption or game download step.
- Do not upload, publish, commit, or share inputs or outputs from a game. This includes **the native executable**, generated code, packed assets, shader caches, object files, profiles, captures, logs, saves, crash reports and local paths. Keep `local/`, `build/`, `recompdata/`, `generated/` and all compiler output private. Ignoring paths in Git does not protect files in manual archives.
- No public release or catalog submission is authorized by these notes. Do not zip this working folder. Any future distribution requires a separate allowlist of original sources and appropriately licensed dependencies, a clean-machine test with no game present, an audit of licenses and generated files, and review of applicable law. Owning a copy does not settle every legal question.

## Native build

The full-program static translation and platform runtime are provided by **[Kirikae](https://github.com/Cor3Duo/kirikae)** by Cor3Duo and contributors, used under the MIT option. Source revision: [304a1093114f9ddbe268897e2ddb5576676d9b11](https://github.com/Cor3Duo/kirikae/tree/304a1093114f9ddbe268897e2ddb5576676d9b11). The initial local asset pack and reference test used their v0.1.2 Windows CLI. Keep [Kirikae's rules](https://github.com/Cor3Duo/kirikae/blob/304a1093114f9ddbe268897e2ddb5576676d9b11/LEGAL.md), license and source notices with the checkout. Its runtime includes an interpreter fallback for undiscovered targets. The Go experiments in this repository are separate from Kirikae.

> MIT License
>
> Copyright (c) 2026 The Kirikae authors
>
> Permission is hereby granted, free of charge, to any person obtaining a copy
> of this software and associated documentation files (the "Software"), to deal
> in the Software without restriction, including without limitation the rights
> to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
> copies of the Software, and to permit persons to whom the Software is
> furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all
> copies or substantial portions of the Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
> IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
> FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
> AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
> LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
> OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
> SOFTWARE.

Kirikae uses Cranelift (Bytecode Alliance), Vulkan through ash, winit, cpal, and other Cargo dependencies. Its Maxwell table credits envytools (MIT, Copyright 2014 Red Hat Inc.); its NVN texture format work credits Savage Wind Recomp (MIT, Copyright 2026 Revivedx and contributors, and Peiikai). The checkout retains those notices. Its documentation credits Switchbrew and other public references. The optional H.264 decoder builds Cisco OpenH264 from source; see the patent and distribution notes in Kirikae's `LEGAL.md`. Do not assume compiler dependencies, codecs or runtime libraries have identical redistribution terms.

Controller support uses the unmodified Windows x64 [Simple DirectMedia Layer 3.4.22](https://github.com/libsdl-org/SDL/releases/tag/release-3.4.22) by Sam Lantinga and contributors (Copyright 1997–2026 Sam Lantinga, zlib license). Keep the upstream `LICENSE.txt`, copied to `local/native/notices/SDL3-LICENSE.txt`. The local software keyboard and graphics adaptations reference [Switchbrew's Software Keyboard documentation](https://switchbrew.org/wiki/Software_Keyboard), [libnx's swkbd definitions](https://github.com/switchbrew/libnx/blob/master/nx/include/switch/applets/swkbd.h) and [envytools' GM107 instruction table](https://github.com/envytools/envytools/blob/master/envydis/gm107.c). `tools/ports.py` applies local modifications to the pinned Kirikae source and retains a private reference copy of the affected files.

The spatial upscaler uses [AMD FidelityFX Super Resolution 1.0](https://github.com/GPUOpen-Effects/FidelityFX-FSR/tree/a21ffb8f6c13233ba336352bdff293894c706575) (Copyright © 2021 Advanced Micro Devices, Inc., MIT). Retain the full [license](https://github.com/GPUOpen-Effects/FidelityFX-FSR/blob/a21ffb8f6c13233ba336352bdff293894c706575/license.txt), copied to `notices/AMD-FSR-LICENSE.txt`, with the compiled shaders. [Khronos glslang 16.7.0](https://github.com/KhronosGroup/glslang/releases/tag/16.7.0) compiles the local wrapper at build time. [Khronos Vulkan Validation Layers](https://github.com/KhronosGroup/Vulkan-ValidationLayers) were used for testing only. No NVIDIA DLSS SDK or runtime is included.

Additional implementation references: [NVIDIA Maxwell texture class definitions](https://github.com/NVIDIA/open-gpu-doc/blob/master/classes/3d/clb097tex.h), [Switchbrew audio services](https://switchbrew.org/wiki/Audio_services) and [libnx audio renderer definitions](https://github.com/switchbrew/libnx/blob/master/nx/include/switch/services/audren.h).

The Go prototype uses [pierrec/lz4 v4.2.0](https://github.com/pierrec/lz4/tree/v4.2.0) (Pierre Curto, BSD-style licenses; retain `LICENSE` and `LICENSE-lz4`) and the Go standard library. Format reference: [Switchbrew NSO0](https://switchbrew.org/wiki/NSO0). Development-only comparison and discovery used [Unicorn](https://www.unicorn-engine.org/), [Capstone](https://www.capstone-engine.org/) and [python-lz4](https://github.com/python-lz4/python-lz4). These test tools are not part of the native game. Build tooling includes Rust, Cargo, MinGW-w64/GCC via WinLibs and Python. No third-party binary distribution is included in the source project.

The private GNU build uses the WinLibs GCC 16.2.0 / MinGW-w64 14.0.0 UCRT r3 versions of `libstdc++-6.dll`, `libgcc_s_seh-1.dll` and `libwinpthread-1.dll`. See the [GCC Runtime Library Exception](https://www.gnu.org/licenses/gcc-exception-3.1.html) and [MinGW-w64/Winpthreads licenses](https://github.com/mingw-w64/mingw-w64/tree/master/mingw-w64-libraries/winpthreads). `local/native/notices/` records the host Cargo dependency metadata and available top-level license files. This inventory is for local review and does not establish redistribution rights.

## RecompLauncher

References: [developer guide](https://recomplauncher.com/sdk-files/guide.md), [project setup](https://github.com/elripalda/RecompLauncher/blob/main/docs/ADD-SUPPORT.md) and [copyright policy](https://recomplauncher.com/dmca). This is a private Windows developer build. It does not claim catalog approval, verified dump status or completed launcher integration.

Before any launcher release: use a single portable entry point for preparation and play, build only from the player's copy, declare the actual supported input formats, keep writes under the install/data paths, and restrict backups to saves and user settings. No keys, bundled game code, self-update, elevation, or dependencies on the developer's files. Check the current schema, clean setup, move, update, controller, backup/restore and uninstall behavior. Keep the unrelated Blue Burst manifest out of this project.
