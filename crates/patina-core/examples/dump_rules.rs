//! Diagnostics: converts the cached filter lists and prints the WebKit rules JSON to stdout.
#[tokio::main(flavor = "current_thread")]
async fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("lists dir"));
    let lists = patina_core::adblock::read_lists(&dir).await;
    print!(
        "{}",
        patina_core::adblock::to_content_rules(&lists).expect("convert")
    );
}
