fn main() {
    env_logger::init();
    let data_dir = std::env::var_os("UNTISX_DATA_DIR")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("XDG_DATA_HOME").map(|d| std::path::PathBuf::from(d).join("untisx"))
        })
        .or_else(|| {
            std::env::var_os("HOME")
                .map(|h| std::path::PathBuf::from(h).join(".local/share/untisx"))
        })
        .unwrap_or_else(|| std::path::PathBuf::from("untisx-data"));
    let lang = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
        .unwrap_or_default();
    untisx::run(data_dir, &lang);
}
