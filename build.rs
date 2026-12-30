fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=assets/serial.ico");
        println!("cargo:rerun-if-changed=assets/windows.rc");
        let version = [
            concat!("BAUD_VERSION_STR=\"", env!("CARGO_PKG_VERSION"), "\""),
            concat!(
                "BAUD_VERSION=",
                env!("CARGO_PKG_VERSION_MAJOR"),
                ",",
                env!("CARGO_PKG_VERSION_MINOR"),
                ",",
                env!("CARGO_PKG_VERSION_PATCH"),
                ",0"
            ),
        ];
        embed_resource::compile("assets/windows.rc", version)
            .manifest_required()
            .expect("compile Windows resources");
    }
}
