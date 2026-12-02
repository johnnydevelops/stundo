fn main() {
    env_logger::init();
    let data_dir = std::env::var_os("UNTISX_DATA_DIR")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("XDG_DATA_HOME").map(|d| std::path::PathBuf::from(d).join("stundo"))
        })
        .or_else(|| {
            std::env::var_os("HOME")
                .map(|h| std::path::PathBuf::from(h).join(".local/share/stundo"))
        })
        .unwrap_or_else(|| std::path::PathBuf::from("stundo-data"));
    let lang = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
        .or_else(sys_locale::get_locale)
        .unwrap_or_default();
    stundo::run(data_dir, &lang);
}
