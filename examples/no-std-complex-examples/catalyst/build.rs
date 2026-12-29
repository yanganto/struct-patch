use no_std_substrate::{Config, Server, Tls};
use std::env;
use std::fs;
use std::path::PathBuf;
use struct_patch::Substrate;

fn main() {
    // The build script runs on the host, so these print for the Catalyst derive.
    Config::expose();
    Tls::expose();
    Server::expose();

    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let memory_x = manifest.join("..").join("memory.x");
    fs::copy(&memory_x, out.join("memory.x")).unwrap();
    println!("cargo:rustc-link-search={}", out.display());
    println!("cargo:rerun-if-changed=../memory.x");
}
