//! Gives the program its icon, its manifest and what Explorer says about it.
fn main() {
    println!("cargo:rerun-if-changed=res");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("res/smooth.ico")
        .set_manifest_file("res/smooth.manifest")
        .set("ProductName", "Smooth U Arke")
        .set("FileDescription", "Smooth U Arke")
        .set("CompanyName", "Smooth contributors")
        .set("OriginalFilename", "Smooth U Arke.exe")
        .set("InternalName", "Smooth U Arke")
        .set("LegalCopyright", "Smooth contributors and Smooth U contributors, GPL-3.0");
    if let Err(e) = r.compile() {
        // The program works without it, for those who build without the resource compiler.
        println!("cargo:warning=no icon: {e}");
    }
}
