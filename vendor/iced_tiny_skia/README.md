# iced_tiny_skia 0.14.0 with one fix

A copy of <https://crates.io/crates/iced_tiny_skia/0.14.0> (MIT, by Héctor Ramón and the iced contributors).

The original moves the clip area of a canvas twice (`Renderer::draw` in `src/lib.rs`), so faders, knobs and icons vanish when the processor draws the window. Remove this folder and the `[patch.crates-io]` entry once iced has fixed it.
