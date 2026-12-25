fn main() {
    println!("cargo:rerun-if-changed=../../assets/icons/icon.ico");

    #[cfg(target_env = "msvc")]
    println!("cargo:rustc-link-arg=/STACK:8388608");

    #[cfg(windows)]
    {
        let ver = env!("CARGO_PKG_VERSION");
        let mut res = winresource::WindowsResource::new();
        let icon_path = "../../assets/icons/icon.ico";
        if std::path::Path::new(icon_path).exists() {
            res.set_icon(icon_path);
        }
        res.set("ProductName", "MinPlayer Setup");
        res.set(
            "FileDescription",
            "MinPlayer MinSetup v4 — Pure Rust GPUI Offline SFX Installer",
        );
        res.set("CompanyName", "MinStudio · Quốc Minh");
        res.set("FileVersion", &format!("{ver}.0"));
        res.set("ProductVersion", ver);
        // Note: `gpui` already embeds the Windows PerMonitorV2 DPI manifest (RT_MANIFEST #1).
        if let Err(e) = res.compile() {
            println!("cargo:warning=winresource compile skipped: {e}");
        }
    }
}
