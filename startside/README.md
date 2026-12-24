# Startside's Mac

The source of the WebAssembly core behind Retroside Mac, Startside's classic Mac widget: Systemless on this branch
(`startside`, Startside's patches over a Systemless release) and the browser wrapper in `wrapper/`. Licensed
GPL-3.0-or-later, as Systemless.

## Building it

With Rust's `wasm32-unknown-unknown` target, `wasm-bindgen-cli` 0.2.129 and Binaryen's `wasm-opt`:

```sh
cd startside/wrapper
cargo build --release --target wasm32-unknown-unknown
wasm-bindgen target/wasm32-unknown-unknown/release/startside_mac.wasm --target web --out-dir target/web
wasm-opt -O3 --strip-debug --strip-producers target/web/startside_mac_bg.wasm -o startside_mac_bg.wasm
```

This gives `startside_mac_bg.wasm` and its glue, `target/web/startside_mac.js`. They are all the core is; Apple's
fonts and the software a person runs are not part of it.
