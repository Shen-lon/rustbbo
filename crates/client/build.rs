const ICON: &str = "branding/icon.ico";
const WINDOW_ICON: &str = "branding/window.ico";
const PRODUCT: &str = "Rustbbo";

fn main() {
    println!("cargo:rerun-if-changed={ICON}");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed={WINDOW_ICON}");
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon(ICON).set_icon_with_id(WINDOW_ICON, "2").set("FileDescription", PRODUCT).set("ProductName", PRODUCT);
        resource.compile().expect("embed icon");
    }
    if std::env::var("TARGET").as_deref() == Ok("i686-pc-windows-msvc") {
        println!("cargo:rustc-link-arg-bins=/LARGEADDRESSAWARE");
    }
}
