use std::collections::HashMap;
use std::path::PathBuf;

fn main() {
    let library_paths = HashMap::from([("lucide".to_string(), PathBuf::from(lucide_slint::lib()))]);
    let config = slint_build::CompilerConfiguration::new().with_library_paths(library_paths);
    slint_build::compile_with_config(".", config).expect("Slint build failed");
}
