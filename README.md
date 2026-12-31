# Fire Emblem Warriors: Three Hopes Static Recompilation

This is a heavily WIP project. Do not expect smooth performance or your particular hardware to be supported.

## Current Features

Press **F1** or **Plus + Minus** together to open the Recomp Settings. These settings are saved to `recompdata\settings.ini`. If changing a setting completely breaks the game, close the game and delete `settings.ini` out of the data directory to restore the defaults.

- **Native resolution rendering**: No baked-in resolution scaling
- **Ultrawide support**: Full 21:9 aspect ratio support, including menus.
- **Anisotropic filtering**: Game default, 2×, 4×, 8× or 16×.
- **Anti-aliasing**: Off, Low, High and FXAA.
- **Shadow resolution**: Game default, High (3072 px) or Ultra (4096 px)
- **Shadow filtering**: Game default or Soft.
- **HDR**: Full HDR support, including a built-in calibration wizard.
- **Native controller button mapping**: Xbox and PlayStation controllers

## Required Files

Note: This project does not include the necessary game files. You must provide your own legal copy with the v65536 patch applied.

To run the game, you need a 1.0.1 extraction of *Fire Emblem Warriors: Three Hopes* and the following files/folders placed in the same directory as the game executable:

- `exefs/`
- `romfs/` (or `romfs.bin`)
- `control.nacp`

## Build Instructions

This project is designed to be compiled from source. Detailed instructions for setting up the environment and compiling the project are located in [BUILD-WINDOWS.md](BUILD-WINDOWS.md).

### High-Level Workflow
If you are building from a fresh checkout, the general process is:

1. **Build the base tool**: Compile the `hopes.exe` command-line tool.
2. **Prepare the project**: Run `prepare` to initialize the local environment and link your game folder.
3. **Fetch dependencies**: Use the provided scripts to fetch the required Kirikae source, SDL3 libraries, and FSR headers.
4. **Compile and Pack**: Run the `build` command to compile the Kirikae runtime and pack the game's RomFS into a single file.
5. **Link**: Run the `link` command to generate the final executable.

For specific commands and troubleshooting, please refer to [BUILD-WINDOWS.md](BUILD-WINDOWS.md).
