fn main() {
    // Same widget style on every platform: Windows 11 (Fluent).
    let config = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config("ui/popup.slint", config).expect("compile ui/popup.slint");
}
