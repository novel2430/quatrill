fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=CC");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    // Bundled SDL3 Objective-C code uses `@available(...)`, which lowers to
    // `___isPlatformVersionAtLeast` from Clang's runtime. Under Thin LTO,
    // `rustc` may not link `libclang_rt.osx.a` automatically.
    let cc = std::env::var("CC").unwrap_or_else(|_| "clang".to_string());
    if let Ok(output) = std::process::Command::new(&cc)
        .arg("--print-resource-dir")
        .output()
        && output.status.success()
    {
        let dir = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        if !dir.is_empty() {
            println!("cargo:rustc-link-search=native={dir}/lib/darwin");
            println!("cargo:rustc-link-lib=static=clang_rt.osx");
        }
    }
}
