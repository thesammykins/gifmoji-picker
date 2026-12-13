#[cfg(target_os = "linux")]
mod inline;
mod klipy;
#[cfg(target_os = "macos")]
mod mac_input;
mod picker;
mod reactions;
mod settings;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(target_os = "macos")]
    if std::env::current_exe()?
        .file_name()
        .is_some_and(|n| n == "ShrugInput")
    {
        return mac_input::run();
    }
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
