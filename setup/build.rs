//! Packs the finished app (named by RK_APP_EXE) into the setup program.
fn main() {
    println!("cargo:rerun-if-env-changed=RK_APP_EXE");
    println!("cargo:rerun-if-changed=../assets/icon.ico");
    let app = std::env::var_os("RK_APP_EXE").map(|p| {
        println!("cargo:rerun-if-changed={}", p.display());
        std::fs::read(&p).expect("RK_APP_EXE cannot be read")
    });
    let out = std::path::Path::new(&std::env::var_os("OUT_DIR").unwrap()).join("app.bin");
    // Without an app the program still compiles, but refuses to install.
    std::fs::write(out, app.unwrap_or_default()).unwrap();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("../assets/icon.ico")
            .set("ProductName", "RK Driver")
            .set("FileDescription", "RK Driver setup (unofficial)")
            .set_manifest(MANIFEST);
        r.compile().expect("could not embed the icon; the Windows SDK is needed");
    }
}

/// Setup only touches the user's own folders, so it must not ask for an administrator.
const MANIFEST: &str = r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
<requestedExecutionLevel level="asInvoker" uiAccess="false"/>
</requestedPrivileges></security></trustInfo></assembly>"#;
