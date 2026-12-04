//! Transparent layer over the webview that draws live pen strokes natively.
//!
//! WebKit repaints at ~22 fps on the tablet; GTK4 paints this layer at the
//! display rate (GPU path fill), so fresh ink keeps up with the pen tip.

use gtk::{gdk, glib, gsk, prelude::*, subclass::prelude::*};
use std::cell::RefCell;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct InkView {
        pub strokes: RefCell<Vec<(u64, gsk::Path, gdk::RGBA)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for InkView {
        const NAME: &'static str = "ExcalidrawInkView";
        type Type = super::InkView;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for InkView {}

    impl WidgetImpl for InkView {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            for (_, path, color) in self.strokes.borrow().iter() {
                snapshot.append_fill(path, gsk::FillRule::Winding, color);
            }
        }
    }
}

glib::wrapper! {
    pub struct InkView(ObjectSubclass<imp::InkView>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl InkView {
    pub fn new() -> Self {
        let view: Self = glib::Object::new();
        view.set_can_target(false); // input goes through to the webview
        view
    }

    /// Show (or replace) stroke `id`.
    pub fn set(&self, id: u64, path: gsk::Path, color: gdk::RGBA) {
        let mut strokes = self.imp().strokes.borrow_mut();
        match strokes.iter_mut().find(|s| s.0 == id) {
            Some(s) => *s = (id, path, color),
            None => strokes.push((id, path, color)),
        }
        drop(strokes);
        self.queue_draw();
    }

    pub fn remove(&self, id: u64) {
        self.imp().strokes.borrow_mut().retain(|s| s.0 != id);
        self.queue_draw();
    }
}
