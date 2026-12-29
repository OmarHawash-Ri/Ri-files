// Puts the icon and the version details inside ri-files.exe. Does nothing on other systems.
fn main() {
    println!("cargo:rerun-if-changed=packaging/ri-files.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("packaging/ri-files.ico").set("ProductName", "Ri Files").set("FileDescription", "Ri Files").set("CompanyName", "Ri");
        res.compile().expect("could not add the icon to the exe");
    }
}
