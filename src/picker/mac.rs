use super::*;
use std::{
    cell::RefCell,
    ffi::{CStr, CString, c_char},
};

unsafe extern "C" {
    fn configure_inline(enabled: bool, trigger: *const c_char, theme: i32);
    fn inline_trusted() -> bool;
    fn request_access();
    fn dismiss_inline();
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
unsafe extern "C" fn shrug_matches(term: *const c_char) -> *const c_char {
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
        input.result = CString::new(serde_json::to_vec(&rows).unwrap()).unwrap();
        input.result.as_ptr()
    })
}

#[unsafe(no_mangle)]
extern "C" fn shrug_show_settings() {
    INPUT.with_borrow(|slot| {
        if let Some(i) = slot {
            i.handle.update(|s, tx| {
                s.preferences(tx);
                s.handle.open()
            })
        }
    });
}

#[unsafe(no_mangle)]
extern "C" fn shrug_inserted() {
    INPUT.with_borrow(|slot| {
        if let Some(i) = slot {
            i.handle.update(|s, tx| {
                if matches!(s.screen, Screen::Setup(setup::Step::Trial)) {
                    s.step(setup::Step::Inserted, tx);
                    s.handle.open();
                }
            })
        }
    });
}
