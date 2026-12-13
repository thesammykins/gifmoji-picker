#[cfg(target_os = "linux")]
mod inline;
mod klipy;
mod picker;
mod reactions;
mod settings;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let settings = settings::Settings::load()?;
    match std::env::args().nth(1).as_deref() {
        #[cfg(target_os = "linux")]
        Some("--ibus") => return inline::run(),
        Some("--config") => println!("{}", settings::path()?.display()),
        _ => picker::run(settings),
    }
    Ok(())
}
