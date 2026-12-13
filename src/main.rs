#[cfg(target_os = "linux")]
mod inline;
mod klipy;
mod picker;
mod reactions;
mod settings;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    match std::env::args().nth(1).as_deref() {
        #[cfg(target_os = "linux")]
        Some("--ibus") => return inline::run(),
        Some("--set-klipy-key") => return klipy::configure(false),
        Some("--remove-klipy-key") => return klipy::configure(true),
        Some("--config") => {
            settings::Settings::load()?;
            println!("{}", settings::path()?.display());
        }
        _ => picker::run(settings::Settings::load()?),
    }
    Ok(())
}
