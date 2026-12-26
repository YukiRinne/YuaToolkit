fn main() {
    // Tauri 2 compiles the application ACL, Windows manifest, version and icon.
    println!("cargo:rerun-if-changed=icons");
    println!("cargo:rerun-if-changed=Cargo.toml");
    tauri_build::build();
}
