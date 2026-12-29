//! Gives the program its icon, version and manifest.

fn main() {
    println!("cargo:rerun-if-changed=assets");
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon("assets/winnotch.ico")
        .set_manifest_file("assets/winnotch.manifest")
        .set("ProductName", "WinNotch")
        .set("FileDescription", "WinNotch")
        .set("LegalCopyright", "MIT licence");
    resource.compile().expect("the Windows SDK's rc.exe is needed for the icon");
}
