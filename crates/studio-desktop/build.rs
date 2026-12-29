use std::collections::HashMap;
use std::path::PathBuf;

fn main() {
    let library_paths = HashMap::from([("lucide".to_string(), PathBuf::from(lucide_slint::lib()))]);
    let config = slint_build::CompilerConfiguration::new().with_library_paths(library_paths);
    slint_build::compile_with_config(".", config).expect("Slint build failed");

    #[cfg(target_os = "windows")]
    if std::env::var_os("CARGO_CFG_TARGET_OS").is_some_and(|os| os == "windows") {
        println!("cargo::rerun-if-changed=ui/icons/app-icon.ico");
        let mut res = winresource::WindowsResource::new();
        res.set_icon("ui/icons/app-icon.ico")
            .set("ProductName", "SceneGrid Studio")
            .set(
                "FileDescription",
                "SceneGrid Studio — Interactive Audio Authoring Workstation",
            );
        res.compile().expect("Windows resource compilation failed");
    }
}
