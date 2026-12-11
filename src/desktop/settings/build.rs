fn main() -> Result<(), slint_build::CompileError> {
    // The same look and the same names for screen readers on every system (15 §15).
    let config = slint_build::CompilerConfiguration::new().with_style("fluent".to_owned());
    slint_build::compile_with_config("ui/app.slint", config)
}
