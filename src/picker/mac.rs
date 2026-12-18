use super::*;
use std::{
    cell::RefCell,
    ffi::{CStr, CString, c_char, c_void},
};

unsafe extern "C" {
    fn configure_inline(enabled: bool, trigger: *const c_char, theme: i32);
    fn inline_trusted() -> bool;
    fn permission_pane() -> *const c_char;
    fn can_try_textedit() -> bool;
    fn copy_gif_item(url: *const c_char, data: *const u8, len: usize) -> bool;
    fn set_gif_data(context: *mut c_void, data: *const u8, len: usize);
    fn append_gif(
        context: *mut c_void,
        url: *const c_char,
        title: *const c_char,
        preview: *const c_char,
    );
    fn request_access();
    fn dismiss_inline();
}

pub(super) fn copy_gif(url: &str, data: &[u8]) -> bool {
    let url = CString::new(url).unwrap();
    unsafe { copy_gif_item(url.as_ptr(), data.as_ptr(), data.len()) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn shrug_preview(url: *const c_char, context: *mut c_void) {
    let url = unsafe { CStr::from_ptr(url) }.to_string_lossy();
    if let Some(data) = klipy::preview(&url) {
        unsafe { set_gif_data(context, data.as_ptr(), data.len()) };
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn shrug_download_gif(url: *const c_char, context: *mut c_void) {
    let url = unsafe { CStr::from_ptr(url) }.to_string_lossy();
    if let Some(data) = klipy::download_gif(&url) {
        unsafe { set_gif_data(context, data.as_ptr(), data.len()) };
    }
}

// AppKit and the AX observer both call back on the main run loop. Keep the
// searchable snapshot independent of Rune's mutable window state.
struct Inline {
    settings: Settings,
    catalog: Catalog,
    handle: AppHandle<Picker>,
    result: CString,
}

thread_local! { static INPUT: RefCell<Option<Inline>> = const { RefCell::new(None) }; }

pub(super) fn configure(s: &Picker) {
    INPUT.with_borrow_mut(|slot| {
        if let Some(input) = slot {
            if s.settings.catalog_changed(&input.settings) {
                input.catalog = Catalog::new(&s.settings);
            }
            input.settings = s.settings.clone();
        } else {
            *slot = Some(Inline {
                settings: s.settings.clone(),
                catalog: Catalog::new(&s.settings),
                handle: s.handle.clone(),
                result: CString::default(),
            });
        }
    });
    let trigger = CString::new(s.settings.trigger.as_str()).unwrap();
    let theme = match s.settings.theme {
        crate::settings::Theme::System => 0,
        crate::settings::Theme::Light => 1,
        crate::settings::Theme::Dark => 2,
    };
    unsafe { configure_inline(s.settings.inline, trigger.as_ptr(), theme) };
}

pub(super) fn trusted() -> bool {
    unsafe { inline_trusted() }
}
pub(super) fn pane() -> &'static str {
    unsafe { CStr::from_ptr(permission_pane()) }
        .to_str()
        .unwrap()
}
pub(super) fn textedit() -> bool {
    unsafe { can_try_textedit() }
}
pub(super) fn request() {
    unsafe { request_access() }
}
pub(super) fn dismiss() {
    unsafe { dismiss_inline() }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn shrug_permits(app: *const c_char, bundle: *const c_char) -> bool {
    let app = unsafe { CStr::from_ptr(app) }.to_string_lossy();
    let bundle = unsafe { CStr::from_ptr(bundle) }.to_string_lossy();
    INPUT.with_borrow(|slot| {
        slot.as_ref()
            .is_some_and(|i| i.settings.permits(&app, &bundle))
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn shrug_forget_key(
    key: *const c_char,
    ctrl: bool,
    logo: bool,
    alt: bool,
    shift: bool,
) -> bool {
    let key = unsafe { CStr::from_ptr(key) }.to_string_lossy();
    INPUT.with_borrow(|slot| {
        slot.as_ref().is_some_and(|i| {
            i.settings.forget_hotkey == crate::settings::chord(&key, ctrl, logo, alt, shift)
        })
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn shrug_forget(value: *const c_char) -> i32 {
    let value = unsafe { CStr::from_ptr(value) }.to_string_lossy();
    history::forget(&value).map(i32::from).unwrap_or(-1)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn shrug_matches(
    term: *const c_char,
    action: *mut usize,
    mixed: *mut usize,
) -> *const c_char {
    let term = unsafe { CStr::from_ptr(term) }.to_string_lossy();
    INPUT.with_borrow_mut(|slot| {
        let Some(input) = slot else {
            return std::ptr::null();
        };
        let rows: Vec<_> = input
            .catalog
            .search(&term, 4)
            .into_iter()
            .map(|r| [r.value, r.name])
            .collect();
        if !term.is_empty() && !term.eq_ignore_ascii_case("settings") {
            unsafe { *action = input.settings.gif_position.index(rows.len()) };
            if input.settings.mixed_gifs {
                unsafe { *mixed = input.settings.mixed_position.index(rows.len()) };
            }
        }
        input.result = CString::new(serde_json::to_vec(&rows).unwrap()).unwrap();
        input.result.as_ptr()
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn shrug_gifs(term: *const c_char, context: *mut c_void) -> bool {
    let term = unsafe { CStr::from_ptr(term) }.to_string_lossy();
    let rows = match klipy::search(&term) {
        Ok(rows) if !rows.is_empty() => rows,
        result => {
            let message = result.err().unwrap_or("No GIFs found");
            let title = CString::new(message).unwrap();
            unsafe { append_gif(context, std::ptr::null(), title.as_ptr(), std::ptr::null()) };
            return matches!(message, klipy::MISSING | klipy::REJECTED);
        }
    };
    for (item, preview) in rows {
        let url = CString::new(item.value).unwrap();
        let title = CString::new(item.name.replace('\0', "")).unwrap();
        let preview = CString::new(preview.as_ref().map_or("", url::Url::as_str)).unwrap();
        unsafe { append_gif(context, url.as_ptr(), title.as_ptr(), preview.as_ptr()) };
    }
    false
}

#[unsafe(no_mangle)]
extern "C" fn shrug_show_settings(klipy: bool) {
    INPUT.with_borrow(|slot| {
        if let Some(i) = slot {
            i.handle.update(move |s, tx| {
                s.preferences(tx);
                if klipy {
                    s.screen = Screen::Klipy;
                    tx.focus("field", false);
                }
                s.handle.open()
            })
        }
    });
}

#[unsafe(no_mangle)]
unsafe extern "C" fn shrug_inserted(value: *const c_char) {
    let value = unsafe { CStr::from_ptr(value) }
        .to_string_lossy()
        .into_owned();
    INPUT.with_borrow(|slot| {
        if let Some(i) = slot {
            i.handle.update(move |s, tx| {
                if matches!(s.screen, Screen::Setup(setup::Step::Trial)) {
                    s.step(setup::Step::Inserted, tx);
                    s.handle.open();
                } else {
                    history::record(&value);
                }
            })
        }
    });
}
