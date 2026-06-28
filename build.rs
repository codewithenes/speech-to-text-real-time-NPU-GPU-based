fn main() {
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os == "windows" {
        if std::path::Path::new("resources/app.rc").exists() {
            embed_resource::compile("resources/app.rc", Vec::<String>::new());
        }
    }
}
