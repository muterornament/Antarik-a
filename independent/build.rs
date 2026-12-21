fn main() {
    #[cfg(feature = "desktop")]
    slint_build::compile_with_config(
        "ui/browser.slint",
        slint_build::CompilerConfiguration::new().with_style("fluent".into()),
    )
    .expect("Compile Antariksa native UI");
}
