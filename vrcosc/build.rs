//! Gives the Windows program its icon and name.

fn main() -> std::io::Result<()> {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=../packaging/icons/blurb.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("../packaging/icons/blurb.ico").set("ProductName", "Blurb").set("FileDescription", "Blurb");
        resource.compile()?;
    }
    Ok(())
}
