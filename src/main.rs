mod catalog;
mod edit;
mod erf;
mod gff;
mod pages;
mod save;
#[cfg(test)]
mod tests;
mod ui;

fn main() {
    let arg = std::env::args_os().nth(1);
    match arg.as_ref().and_then(|v|v.to_str()){
        Some("--help"|"-h")=>println!("Usage: kse-linux [FOLDER]\n\nOpen a KotOR I or II PC save slot, saves directory or game folder."),
        Some("--version"|"-V")=>println!("kse-linux {}",env!("CARGO_PKG_VERSION")),
        _=>ui::run(arg.map(std::path::PathBuf::from))
    }
}
