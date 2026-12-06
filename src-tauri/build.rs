fn main() {
    // Release builds run elevated (hooks and window management also work on
    // admin windows). Dev builds and `TACHYON_AS_INVOKER=1` builds run as the
    // normal user so `tauri dev` / test runs need no UAC prompt.
    println!("cargo:rerun-if-env-changed=TACHYON_AS_INVOKER");
    println!("cargo:rerun-if-changed=manifests");
    let profile = std::env::var("PROFILE").unwrap_or_default();
    let as_invoker = std::env::var("TACHYON_AS_INVOKER").map(|v| v == "1").unwrap_or(false);
    let manifest = if profile == "release" && !as_invoker {
        include_str!("manifests/admin.manifest")
    } else {
        include_str!("manifests/invoker.manifest")
    };
    let windows = tauri_build::WindowsAttributes::new().app_manifest(manifest);
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows)).expect("failed to run tauri-build");
}
