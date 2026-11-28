fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/icon.ico");
        println!("cargo:rerun-if-changed=app.manifest");
        let mut res = winres::WindowsResource::new();
        res.set_icon("assets/icon.ico");
        res.set_manifest_file("app.manifest");
        res.set("ProductName", "DriverUpdater");
        res.set("FileDescription", "Ad-free Windows Driver & Runtime Updater");
        res.set("LegalCopyright", "Open Source (MIT)");
        if let Err(e) = res.compile() {
            println!("cargo:warning=winres compile warning: {e}");
        }
    }
}
