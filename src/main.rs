mod catalog;
mod edit;
mod erf;
mod gff;
mod kjk;
mod pages;
mod save;
#[cfg(test)]
mod tests;
mod tga;
mod ui;
mod update;

fn main() {
    let arg = std::env::args_os().nth(1);
    match arg.as_ref().and_then(|v| v.to_str()) {
        Some("--help" | "-h") => println!(
            "Usage: kse-linux [FOLDER | --credits | --check-update | --update]\n\n\
             Open a KotOR I or II PC save slot, saves directory or game folder.\n\
             --check-update  Check GitHub without downloading.\n\
             --update        Install the latest stable AppImage.\n\
             Set KSE_NO_UPDATE=1 to skip startup update checks."
        ),
        Some("--credits") => print!("{}", include_str!("../CREDITS.md")),
        Some("--version" | "-V") => println!("kse-linux {}", env!("CARGO_PKG_VERSION")),
        Some(flag @ ("--check-update" | "--update")) => match update::run(flag == "--update") {
            Ok(message) => println!("{message}"),
            Err(e) => {
                eprintln!("Update failed: {e:#}");
                std::process::exit(1)
            }
        },
        _ => ui::run(arg.map(std::path::PathBuf::from)),
    }
}
