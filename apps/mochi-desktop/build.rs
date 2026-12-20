//! Puts the icons and the version into the program file.

fn main() {
    println!("cargo:rerun-if-changed=icons");
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon_with_id("icons/mochi.ico", "1")
        .set_icon_with_id("icons/tray.ico", "2")
        .set("ProductName", "MOCHI")
        .set("FileDescription", "MOCHI")
        .set("OriginalFilename", "MOCHI.exe")
        .set("LegalCopyright", "MOCHI");
    if let Err(error) = resource.compile() {
        println!("cargo:warning=built without icons: {error}");
    }
}
