use std::env;

fn main() {
    // cef-dll-sys copies libcef.so and the rest of the CEF runtime next to the binary; let the
    // loader find it there without LD_LIBRARY_PATH. Checked against the target, not the host,
    // for cross builds.
    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("linux") {
        println!("cargo::rustc-link-arg-bins=-Wl,-rpath,$ORIGIN");
    }
}
