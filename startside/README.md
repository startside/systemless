# Startside's Mac

The source of the WebAssembly core behind Retroside Mac, Startside's classic Mac widget: Systemless on this branch
(`startside`, Startside's patches over a Systemless release) and the browser wrapper in `wrapper/`. Licensed
GPL-3.0-or-later, as Systemless.

## Building it

With Rust (1.99.1 was used) and its `wasm32-unknown-unknown` target, `wasm-bindgen-cli` 0.2.129 and Binaryen's
`wasm-opt` (134 was used):

```sh
cd startside/wrapper
RUSTFLAGS= cargo build --locked --release --target wasm32-unknown-unknown
wasm-bindgen --target web --no-typescript --out-dir target/web \
  target/wasm32-unknown-unknown/release/startside_mac.wasm
wasm-opt -O3 --strip-debug --strip-producers target/web/startside_mac_bg.wasm -o startside_mac_bg.wasm
```

The empty `RUSTFLAGS` leaves out the flags in Systemless's `.cargo/config.toml` (SIMD, a 4 MB stack), as Startside's
build does. This gives `startside_mac_bg.wasm` and its glue, `target/web/startside_mac.js`, which is all the core is:
Apple's fonts and the software a person runs are not part of it. Built this way on macOS (arm64) on December 24, 2026,
they had these SHA-256 checksums:

```
91227fbcfc239360e5b373c236597c751c1a4765c9ad98c94f184f4d7b28d08c  startside_mac_bg.wasm
b1d7a5737a3be4a0a70e0c4cfb323606179c6d5eed91cce01697bf9da43b33d0  startside_mac.js
```
