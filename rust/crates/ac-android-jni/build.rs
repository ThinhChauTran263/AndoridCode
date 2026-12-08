fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // On Windows MinGW/llvm-mingw host builds, the JNI cdylib exports are #[cfg(target_os = "android")],
    // which causes ld.lld to default to --export-all-symbols across bundled SQLite/ring/zstd and
    // exceed the PE/COFF 65,535 export limit. Exclude internal dependency symbols on Windows host cdylibs.
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        println!("cargo:rustc-cdylib-link-arg=-Wl,--exclude-all-symbols");
    }
}
