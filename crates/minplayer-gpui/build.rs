fn main() {
    println!("cargo:rerun-if-changed=../../assets/icons/icon.ico");

    // Ensure deep GPUI DirectX 11 render trees have generous 8 MiB thread stack on MSVC Windows.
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
        res.set("ProductName", "MinPlayer");
        res.set(
            "FileDescription",
            "MinPlayer v4 — Pure Rust GPUI Music Pro & Cinema Pro Suite",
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
