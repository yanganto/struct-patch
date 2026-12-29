fn main() {
    println!("cargo:rustc-check-cfg=cfg(use_alloc)");
    println!("cargo:rustc-check-cfg=cfg(use_std)");

    let on = |name: &str| std::env::var_os(format!("CARGO_FEATURE_{name}")).is_some();

    if on("ALLOC") || (on("NESTING") && on("LOG")) {
        println!("cargo:rustc-cfg=use_alloc");
    }

    // `Substrate::expose` prints for the build script, which only a target with std can do.
    // A build dependency is compiled for the host, so `expose` still prints there.
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if !matches!(target_os.as_str(), "none" | "unknown" | "") {
        println!("cargo:rustc-cfg=use_std");
    }
}
