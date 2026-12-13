//! A deterministic fingerprint of every file that can change rendered HTML.
//! It is identical across replicas built from the same commit and changes on
//! any template/CSS/source edit, so ETags cannot survive a deploy.

use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=templates");
    println!("cargo:rerun-if-changed=static/app.css");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=Cargo.lock");
    println!("cargo:rerun-if-changed=data/home.json");
    println!("cargo:rerun-if-changed=build.rs");

    let mut files = Vec::new();
    collect(Path::new("src"), &mut files);
    collect(Path::new("templates"), &mut files);
    files.push(PathBuf::from("static/app.css"));
    files.push(PathBuf::from("Cargo.toml"));
    files.push(PathBuf::from("Cargo.lock"));
    files.push(PathBuf::from("data/home.json"));
    files.push(PathBuf::from("build.rs"));
    files.sort();

    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for path in files {
        hash = mix(hash, path.to_string_lossy().as_bytes());
        match fs::read(&path) {
            Ok(bytes) => hash = mix(hash, &bytes),
            Err(error) => panic!("cannot read {}: {error}", path.display()),
        }
    }
    println!("cargo:rustc-env=KW_BUILD_FINGERPRINT={hash:016x}");
}

fn collect(dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap_or_else(|error| panic!("cannot read {dir:?}: {error}")) {
        let path = entry.expect("directory entry").path();
        if path.is_dir() {
            collect(&path, files);
        } else {
            files.push(path);
        }
    }
}

/// FNV-1a; deterministic across build hosts, unlike `DefaultHasher`.
fn mix(mut hash: u64, bytes: &[u8]) -> u64 {
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}
