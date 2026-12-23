fn main() {
    println!("cargo:rerun-if-changed=../../desktop/assets/icon.ico");
    winresource::WindowsResource::new()
        .set_icon("../../desktop/assets/icon.ico")
        .set("ProductName", "VuNMix")
        .set("FileDescription", "VuNMix Windows Control Center")
        .set("OriginalFilename", "VuNMix.exe")
        .set("CompanyName", "VuNL")
        .compile()
        .expect("Windows resources");
}
