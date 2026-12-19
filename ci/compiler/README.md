# Portable OSDI 0.5 compiler candidates

Modified on 2026-11-18 in the personal `cdaunt/OpenVAF` fork: OSDI Jacobian
constness analysis, native linker discovery and portable compiler distribution.
This modified work is provided under the GNU GPL version 3; see `LICENSE`.
Bug and fix record: https://github.com/cdaunt/OpenVAF/issues/2.

The fork's `mb-experimental-gdsf` branch combines `mb-experimental` with the
numerical IR exporter. Pushes to this integration branch run the `OSDI 0.5
compiler artifacts` workflow; matching pull requests and manual runs can also
build candidates. The workflow builds Linux x86_64 (Ubuntu 24.04 baseline),
macOS arm64/x86_64 (minimum macOS 13.0) and Windows x86_64 (Windows 10/Server 2022
or newer). It uploads candidates
for 30 days. Qualified archives can also be attached to a tagged prerelease
with their source archive, SHA-256 files and portable-check receipts. Pin a tested commit and archive
checksum; never implicitly select the newest branch build.

## Download and use

Download the matching platform artifact from a successful workflow run. Verify
its SHA-256 checksums, then extract the inner compiler ZIP, preserving executable
permissions on Unix. Keep its `bin`, `lib`, license and third-party directories
together. Run `bin/openvaf-r --target_cpu generic model.va -o model.osdi` (use
`bin/openvaf-r.exe` on Windows). No Pixi, Python, LLVM, MSYS2, GCC, Rust or Xcode
installation is required by the compiler archive. Normal platform system runtime
libraries remain prerequisites; this is a relocatable archive, not a static binary.

The archive also includes `bin/openvaf-numerical-ir` (`.exe` on Windows):
`openvaf-numerical-ir model.va model.ir.json` emits the versioned data-only
`circuit-numerical-ir` v1 stateless electrical F/Q profile. It requires neither
LLVM nor Rust at use time. An independent consumer can validate that artifact
and generate its own numerical implementation without linking OpenVAF crates.
This is a separate offline model-compilation step, not a simulation RPC protocol.
See `openvaf/numerical-ir-export/README.md` in the corresponding source archive.
The portable archive test also runs the JSON exporter after relocation with an
empty tool search path. Every platform must emit the same canonical semantic
SHA-256 for the independently qualified nonlinear RC fixture (including F/Q,
preparation, branches and sparse Jacobians); producer provenance is excluded
from that comparison. Checks also move source files through paths containing
spaces and Unicode and require unsupported integer parameters to reject without
an artifact. The general Rust CI runs the same exporter checks under both
Windows GNU environments and its Linux/macOS LLVM toolchains. Native numerical parity and Enzyme gradients are
downstream qualification gates, not claims made by this serialization check.

The marker `bin/openvaf-portable` selects native linking through the bundled LLD
using executable-relative paths. Portable mode supports the native target only.
Explicit `--linker` overrides retain upstream behavior for advanced toolchains;
cross-compilation is not qualified by these archives. macOS libraries resolve
system symbols through their loading host, without an embedded Apple SDK.
Windows import libraries are generated from the operating system UCRT and
KernelBase stack-probe exports. The small floating-point-use marker object has
its complete 0BSD license in `lib/windows_runtime.c`. A separate Windows test DLL
checks floating-point and 32 KiB stack-frame support after relocation.

## Build and verification

Producer CI uses the same checked-in `pixi.toml` and `pixi.lock` on all four
targets, with conda-forge LLVM/Clang/LLD 21.1.8 and Rust 1.94.0. Run
`pixi install --locked` and `pixi run build`. Producer build machines still need
their normal platform build prerequisites (including the MSVC build environment
on Windows and developer tools on macOS); consumers do not.

Run `pixi run python ci/compiler/check_metadata.py target/release/openvaf-r
build/metadata-check` (append `.exe` on Windows). Package using
`pixi run python ci/compiler/package.py target/release/openvaf-r x86_64-linux`,
with the platform-appropriate binary and target. Packaging requires a committed,
clean tracked source tree and installed Pixi package caches for license capture.

The compiler ZIP contains source provenance, a dependency inventory, third-party
package/license/source recipe records, and affine/nonlinear OSDI 0.5 regression
fixtures. The separate source ZIP is the exact Git commit, including the fix and
build scripts. Keep it available alongside the binaries under the included GPL
terms. `pixi.lock` records dependency URLs and checksums.

CI extracts the exact archive to a path containing spaces and Unicode, hides its
producer Pixi environment, clears tool search paths, and compiles and loads both
regression models. The separate `*-portable-check.json` receipt identifies the
archive checksum tested. Only passing jobs upload artifacts. Full downstream
model-catalog numerical qualification and detached public-facade checks remain
separate from this focused compiler gate. Application developers consume prebuilt
`.osdi` packs and do not need these compiler archives.

## Descriptor regression snapshots

The broad compiler integration suite is enabled by `RUN_DEV_TESTS=1`, including
on Linux LLVM CI and both macOS jobs. Its checked snapshots include the fork's
constant-Jacobian metadata. The numerical exporter fixture checks and portable
archive tests run independently of that development-test switch. Snapshot
updates must preserve node/parameter layouts, Jacobian coordinates and all other
flags; verify each changed constant classification against the compiler change
and rerun without `UPDATE_EXPECT` before accepting it.

## Fixed-size real parameter arrays

The compiler supports fixed-size one-dimensional real parameter arrays with
literal element reads and contiguous OSDI storage. The metadata and relocated
archive checks compile `parameter_arrays.va` and verify complete-array defaults
and overrides for both model- and instance-scoped parameters. The fixture retains
two circuit nodes: reference parameters add no circuit unknowns. General array
syntax, array range constraints and simulation-host transport require separate
support; consult `Verilog-A.md` for the supported syntax.
