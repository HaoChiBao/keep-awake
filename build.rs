fn main() {
    let target = std::env::var("TARGET").unwrap_or_default();
    if target.contains("windows") {
        embed_resource::compile("stim-awake.rc", embed_resource::NONE);
    }
}
