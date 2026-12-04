//! Page text input that opens GNOME's on-screen keyboard.
//!
//! WebKitGTK 2.54.3 (Debian 13) never asks GTK for the on-screen keyboard, so
//! GNOME shows it for no text field in the page. 2.54.4 asks, but not for
//! fields focused by a script, and every pen tap reaches the page as a script
//! event (pen.rs). This is WebKit's own GTK input method context
//! (WebKitInputMethodContextImplGtk) ported, asking for the keyboard on every
//! focus-in. GNOME decides whether to show it; other desktops ignore the request.

use std::{cell::RefCell, ffi::c_char};

use gtk::{gdk, glib, glib::translate::*, pango, prelude::*, subclass::prelude::*};
use webkit6::{ffi, prelude::*, InputHints, InputPurpose};

mod imp {
    use super::*;

    pub struct OskContext {
        pub im: gtk::IMMulticontext,
        /// Surrounding text and cursor byte index, handed to the IM on request.
        pub surrounding: RefCell<(String, i32)>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for OskContext {
        const NAME: &'static str = "ExcalidrawOskContext";
        type Type = super::OskContext;
        type ParentType = webkit6::InputMethodContext;

        fn new() -> Self {
            Self { im: gtk::IMMulticontext::new(), surrounding: RefCell::default() }
        }
    }

    impl ObjectImpl for OskContext {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();
            obj.connect_input_purpose_notify(|o| {
                o.imp().im.set_input_purpose(purpose(o.input_purpose()));
            });
            obj.connect_input_hints_notify(|o| o.imp().im.set_input_hints(hints(o.input_hints())));
            self.im.set_input_hints(hints(obj.input_hints()));

            let weak = obj.downgrade();
            self.im.connect_preedit_start(glib::clone!(#[strong] weak, move |_| {
                if let Some(o) = weak.upgrade() { o.emit_by_name::<()>("preedit-started", &[]) }
            }));
            self.im.connect_preedit_changed(glib::clone!(#[strong] weak, move |_| {
                if let Some(o) = weak.upgrade() { o.emit_by_name::<()>("preedit-changed", &[]) }
            }));
            self.im.connect_preedit_end(glib::clone!(#[strong] weak, move |_| {
                if let Some(o) = weak.upgrade() { o.emit_by_name::<()>("preedit-finished", &[]) }
            }));
            self.im.connect_commit(glib::clone!(#[strong] weak, move |_, text| {
                if let Some(o) = weak.upgrade() { o.emit_by_name::<()>("committed", &[&text]) }
            }));
            // The on-screen keyboard's Backspace deletes through this, not a key event.
            self.im.connect_delete_surrounding(glib::clone!(#[strong] weak, move |_, offset, n_chars| {
                if let Some(o) = weak.upgrade() {
                    o.emit_by_name::<()>("delete-surrounding", &[&offset, &(n_chars.max(0) as u32)]);
                }
                true
            }));
            self.im.connect_retrieve_surrounding(move |im| {
                if let Some(o) = weak.upgrade() {
                    let (text, cursor) = &*o.imp().surrounding.borrow();
                    im.set_surrounding_with_selection(text, *cursor, *cursor);
                }
                true
            });
        }
    }
}

glib::wrapper! {
    pub struct OskContext(ObjectSubclass<imp::OskContext>) @extends webkit6::InputMethodContext;
}

impl OskContext {
    pub fn new(client: &impl IsA<gtk::Widget>) -> Self {
        let ctx: Self = glib::Object::new();
        ctx.imp().im.set_client_widget(Some(client));
        ctx
    }

    /// Ask for the keyboard again, e.g. when a pen taps the focused field after it was dismissed.
    pub fn show_keyboard(&self) {
        self.imp().im.activate_osk(None::<gdk::Event>);
    }
}

fn purpose(p: InputPurpose) -> gtk::InputPurpose {
    match p {
        InputPurpose::Digits => gtk::InputPurpose::Digits,
        InputPurpose::Number => gtk::InputPurpose::Number,
        InputPurpose::Phone => gtk::InputPurpose::Phone,
        InputPurpose::Url => gtk::InputPurpose::Url,
        InputPurpose::Email => gtk::InputPurpose::Email,
        InputPurpose::Password => gtk::InputPurpose::Password,
        _ => gtk::InputPurpose::FreeForm,
    }
}

/// WebKit's mapping, minus INHIBIT_OSK (see the module comment).
fn hints(h: InputHints) -> gtk::InputHints {
    let mut g = if h.contains(InputHints::SPELLCHECK) { gtk::InputHints::SPELLCHECK } else { gtk::InputHints::NO_SPELLCHECK };
    for (w, gh) in [
        (InputHints::LOWERCASE, gtk::InputHints::LOWERCASE),
        (InputHints::UPPERCASE_CHARS, gtk::InputHints::UPPERCASE_CHARS),
        (InputHints::UPPERCASE_WORDS, gtk::InputHints::UPPERCASE_WORDS),
        (InputHints::UPPERCASE_SENTENCES, gtk::InputHints::UPPERCASE_SENTENCES),
    ] {
        if h.contains(w) {
            g |= gh;
        }
    }
    g
}

unsafe fn im<'a>(ctx: *mut ffi::WebKitInputMethodContext) -> &'a imp::OskContext {
    (*(ctx as *const <imp::OskContext as ObjectSubclass>::Instance)).imp()
}

unsafe extern "C" fn set_enable_preedit(ctx: *mut ffi::WebKitInputMethodContext, enabled: glib::ffi::gboolean) {
    im(ctx).im.set_use_preedit(enabled != 0);
}

unsafe extern "C" fn get_preedit(
    ctx: *mut ffi::WebKitInputMethodContext,
    text: *mut *mut c_char,
    underlines: *mut *mut glib::ffi::GList,
    cursor: *mut u32,
) {
    let (s, attrs, offset) = im(ctx).im.preedit_string();
    if !text.is_null() {
        *text = s.to_glib_full();
    }
    if !underlines.is_null() {
        *underlines = std::ptr::null_mut();
        let mut it = attrs.iterator();
        loop {
            if it.get(pango::AttrType::Underline).is_some() {
                let (start, end) = it.range();
                let u = ffi::webkit_input_method_underline_new(start.max(0) as u32, end.max(0) as u32);
                *underlines = glib::ffi::g_list_prepend(*underlines, u.cast());
            }
            if !it.next_style_change() {
                break;
            }
        }
    }
    if !cursor.is_null() {
        *cursor = offset.max(0) as u32;
    }
}

unsafe extern "C" fn filter_key_event(ctx: *mut ffi::WebKitInputMethodContext, ev: *mut gdk::ffi::GdkEvent) -> glib::ffi::gboolean {
    let ev: Borrowed<gdk::Event> = from_glib_borrow(ev);
    im(ctx).im.filter_keypress(&*ev).into_glib()
}

unsafe extern "C" fn focus_in(ctx: *mut ffi::WebKitInputMethodContext) {
    let im = &im(ctx).im;
    im.focus_in();
    im.activate_osk(None::<gdk::Event>);
}

unsafe extern "C" fn focus_out(ctx: *mut ffi::WebKitInputMethodContext) {
    im(ctx).im.focus_out();
}

unsafe extern "C" fn cursor_area(ctx: *mut ffi::WebKitInputMethodContext, x: i32, y: i32, w: i32, h: i32) {
    im(ctx).im.set_cursor_location(&gdk::Rectangle::new(x, y, w, h));
}

unsafe extern "C" fn surrounding(ctx: *mut ffi::WebKitInputMethodContext, text: *const c_char, len: u32, cursor: u32, _sel: u32) {
    let bytes = if text.is_null() { &[][..] } else { std::slice::from_raw_parts(text.cast::<u8>(), len as usize) };
    *im(ctx).surrounding.borrow_mut() = (String::from_utf8_lossy(bytes).into_owned(), cursor as i32);
}

unsafe extern "C" fn reset(ctx: *mut ffi::WebKitInputMethodContext) {
    im(ctx).im.reset();
}

// webkit6 has no subclassing support for InputMethodContext; fill its vfuncs here.
unsafe impl IsSubclassable<imp::OskContext> for webkit6::InputMethodContext {
    fn class_init(class: &mut glib::Class<Self>) {
        Self::parent_class_init::<imp::OskContext>(class);
        let k = class.as_mut();
        k.set_enable_preedit = Some(set_enable_preedit);
        k.get_preedit = Some(get_preedit);
        k.filter_key_event = Some(filter_key_event);
        k.notify_focus_in = Some(focus_in);
        k.notify_focus_out = Some(focus_out);
        k.notify_cursor_area = Some(cursor_area);
        k.notify_surrounding = Some(surrounding);
        k.reset = Some(reset);
    }
}
