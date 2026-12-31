# Nebula Engine Beta 1.12.1: source code

`engine/` is the full source tree of release `moteur-1.12.1`: Tequila 1.0.0 (https://github.com/recompdev/tequila, commit `e5ae11a553eb8b06925acf306d99958245f9bce5`) with our changes applied, December 2026. GPL-3.0-or-later, no warranty.

## Check it
- The folder's Git tree is `153bf4c0ac6d6012e2beb285adee0e299d6adcc3` (`git rev-parse <commit>:engine`).
- Tequila 1.0.0 plus `nebula-engine-1.12.1.patch`, from the release archive, gives the same tree.
- To see only our changes, compare `engine/` with Tequila `v1.0.0`: 358 files.

## Build
Needs Rust, Visual Studio (C++) and Microsoft's DXC compiler (variable `DXC`). From `engine/`, in cmd:

```bat
set RUSTFLAGS=-C target-cpu=x86-64-v3
set TEQUILA_BUILD_ID=nebula-1.12.1
cd native
cargo build --release --locked -p tequila-game --lib --target x86_64-pc-windows-msvc
cargo build --release --locked -p tequila-game --bin tequila-native --target x86_64-pc-windows-msvc
cd ..
set TEQUILA_NATIVE_DIR=%CD%\native\target\x86_64-pc-windows-msvc\release
set TEQUILA_NATIVE_LIST=render.pipelines
set TEQUILA_NATIVE_D3D12=D3D12Core.dll
cargo build --release --locked -p larp --features native-pack --target x86_64-pc-windows-msvc
```

The published program was also guided by a recording of one of our play sessions (`-C profile-use`): it changes the order and the speed of the code, not what it does. Without it, the engine builds the same way.

The resulting `tequila.exe` is published as `vodka.exe`. In the published file, the Windows account name was replaced where it appeared in error-message paths.

Two inputs are not in this folder:
- `render.pipelines`: the pipeline list carried by the official Tequila 0.8.1 program (descriptions, no game file). Without this variable the engine still builds, with a shorter list.
- `D3D12Core.dll`: Microsoft's file, from the official Tequila 0.8.1 archive (`native/D3D12`).

`.gitattributes` in `engine/` sets the line endings used for the shader cache identity: clone with Git instead of copying files by hand.
