//! Writes the version and build number into the Windows program, where Explorer
//! shows them. Does nothing when building for, or on, anything else.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=MAZIE_BUILD");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        version_resource();
    }
}

#[cfg(windows)]
fn version_resource() {
    let part = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    let (major, minor, patch) =
        (part("CARGO_PKG_VERSION_MAJOR"), part("CARGO_PKG_VERSION_MINOR"), part("CARGO_PKG_VERSION_PATCH"));
    let build = part("MAZIE_BUILD");
    let text = format!("{major}.{minor}.{patch}.{build}");
    let number = major << 48 | minor << 32 | patch << 16 | build;
    let mut resource = winresource::WindowsResource::new();
    resource
        .set("ProductName", "MazieSaver2")
        .set("FileDescription", "MazieSaver2 screen saver")
        .set("OriginalFilename", "MazieSaver2.scr")
        .set("LegalCopyright", "Copyright (c) 2026 Andy Buchanan")
        .set("FileVersion", &text)
        .set("ProductVersion", &text)
        .set_version_info(winresource::VersionInfo::FILEVERSION, number)
        .set_version_info(winresource::VersionInfo::PRODUCTVERSION, number);
    resource.compile().expect("could not write the version resource");
}
