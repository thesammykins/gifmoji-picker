use crate::{reactions::Catalog, settings::Settings};
use std::ffi::{CStr, CString, c_char};

// InputMethodKit calls these synchronously on its main thread. Only a marked
// shortcode is passed to the catalogue, never surrounding document text.
struct Input {
    settings: Settings,
    catalog: Catalog,
    result: CString,
}

unsafe extern "C" {
    fn run_input(input: *mut std::ffi::c_void);
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let settings = Settings::load()?;
    let mut input = Input {
        catalog: Catalog::new(&settings),
        settings,
        result: CString::default(),
    };
    unsafe { run_input((&raw mut input).cast()) };
    Ok(())
}

#[unsafe(no_mangle)]
unsafe extern "C" fn shrug_trigger(
    input: &mut Input,
    app: *const c_char,
    bundle: *const c_char,
) -> *const c_char {
    let Ok(settings) = Settings::load() else {
        return std::ptr::null();
    };
    let app = unsafe { CStr::from_ptr(app) }.to_string_lossy();
    let bundle = unsafe { CStr::from_ptr(bundle) }.to_string_lossy();
    if !settings.inline || !settings.permits(&app, &bundle) {
        return std::ptr::null();
    }
    if settings.skin_tone != input.settings.skin_tone
        || settings.shortcuts != input.settings.shortcuts
    {
        input.catalog = Catalog::new(&settings)
    }
    input.settings = settings;
    input.result = CString::new(input.settings.trigger.as_str()).unwrap();
    input.result.as_ptr()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn shrug_matches(input: &mut Input, term: *const c_char) -> *const c_char {
    let term = unsafe { CStr::from_ptr(term) }.to_string_lossy();
    let rows: Vec<_> = input
        .catalog
        .search(&term, 5)
        .into_iter()
        .map(|r| [r.value, r.name])
        .collect();
    input.result = CString::new(serde_json::to_vec(&rows).unwrap()).unwrap();
    input.result.as_ptr()
}
