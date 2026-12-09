//! `cargo run -p gfc-ffi --features bindgen --bin uniffi-bindgen -- generate ...`
//! (dibungkus `just android-lib`): membangkitkan binding Kotlin dari library.

fn main() {
    uniffi::uniffi_bindgen_main();
}
