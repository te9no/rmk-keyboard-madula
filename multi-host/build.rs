fn main() {
    println!("cargo:rustc-check-cfg=cfg(madula_multi_host)");
    println!("cargo:rustc-cfg=madula_multi_host");
    if std::env::var_os("CARGO_FEATURE_MADULA_RYNK").is_some() { println!("cargo:rustc-env=RMK_APPLICATION_FEATURES=madula-rynk"); }
    let root = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
    println!("cargo:rustc-env=KEYBOARD_TOML_PATH={}", root.join("keyboard.toml").display());
    println!("cargo:rerun-if-changed=keyboard.toml");
    println!("cargo:rustc-link-search={}",root.parent().unwrap().display());
    println!("cargo:rustc-link-arg=--nmagic");
    println!("cargo:rustc-link-arg=-Tlink.x");
    println!("cargo:rustc-link-arg=-Tdefmt.x");
}