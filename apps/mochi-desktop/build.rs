//! Puts the icons and the version into the program file.

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls"
    version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application>
    <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
    <requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
</assembly>"#;

fn main() {
    println!("cargo:rerun-if-changed=icons");
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon_with_id("icons/mochi.ico", "1")
        .set_icon_with_id("icons/tray.ico", "2")
        // Modern buttons and text fields.
        .set_manifest(MANIFEST)
        .set("ProductName", "MOCHI")
        .set("FileDescription", "MOCHI")
        .set("OriginalFilename", "MOCHI.exe")
        .set("LegalCopyright", "MOCHI");
    if let Err(error) = resource.compile() {
        println!("cargo:warning=built without icons: {error}");
    }
}
