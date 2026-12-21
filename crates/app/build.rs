fn main() {
    // Embed the app icon into app-server.exe on Windows so the exe,
    // its shortcuts, and the portable zip all show the Dr Oryx icon
    // instead of the generic Windows placeholder. No-op elsewhere.
    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("app-icon.ico");
        res.compile().expect("failed to embed app icon");
    }
    println!("cargo:rerun-if-changed=app-icon.ico");
}
