fn main() {
    // The same style everywhere, so that the layout is too.
    let config = slint_build::CompilerConfiguration::new().with_style("fluent".to_owned());
    slint_build::compile_with_config("ui/window.slint", config).expect("the interface compiles");
}
