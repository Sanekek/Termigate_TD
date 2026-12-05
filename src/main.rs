#[cfg(unix)]
mod native;

#[cfg(unix)]
fn main() {
    native::main();
}

// The browser starts the wasm-bindgen library from JavaScript.
#[cfg(target_arch = "wasm32")]
fn main() {}
