fn main() {
    println!("cargo:rerun-if-changed=assets/harbor.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    winresource::WindowsResource::new().set_icon("assets/harbor.ico").compile().expect("icon resource");
}
