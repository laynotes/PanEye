fn main() {
    #[cfg(target_os = "windows")]
    {
        if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
            let manifest_dir = std::path::PathBuf::from(
                std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR set"),
            );
            let rc_file = manifest_dir.join("resources").join("paneye.rc");
            let icon_dir = manifest_dir
                .join("..")
                .join("..")
                .join("assets")
                .join("icon");
            let icon_file = icon_dir.join("PanEye.ico");

            println!("cargo:rerun-if-changed={}", rc_file.display());
            println!("cargo:rerun-if-changed={}", icon_file.display());

            if icon_file.exists() {
                embed_resource::compile(&rc_file, embed_resource::ParamsIncludeDirs([&icon_dir]))
                    .manifest_optional()
                    .expect("paneye.rc compiles cleanly");
            } else {
                println!(
                    "cargo:warning=PanEye.ico not found at {}; skipping Windows icon resource",
                    icon_file.display()
                );
            }
        }
    }
}
