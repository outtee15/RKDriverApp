//! Gives the exe its icon and file details in Windows.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("assets/icon.ico").set("ProductName", "RK Driver").set("FileDescription", "RK Driver (unofficial)");
        r.compile().expect("could not embed the icon; the Windows SDK is needed");
    }
}
