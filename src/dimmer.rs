use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

mod imp {
    use std::cell::Cell;

    use gtk::{gdk, glib, graphene, prelude::*, subclass::prelude::*};

    /// Dimming is cut into tiles so that a moving edge changes only the tiles it crosses.
    const TILE: f32 = 256.0;

    #[derive(Default)]
    pub struct Dimmer {
        pub hole: Cell<Option<(f32, f32, f32, f32)>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Dimmer {
        const NAME: &'static str = "GlintDimmer";
        type Type = super::Dimmer;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Dimmer {}

    impl WidgetImpl for Dimmer {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let width = self.obj().width() as f32;
            let height = self.obj().height() as f32;
            let dim = gdk::RGBA::new(0.0, 0.0, 0.0, 0.35);
            let Some((left, top, right, bottom)) = self.hole.get() else {
                snapshot.append_color(&dim, &graphene::Rect::new(0.0, 0.0, width, height));
                return;
            };
            let fill = |rect: (f32, f32, f32, f32), color: &gdk::RGBA| {
                if rect.2 > 0.0 && rect.3 > 0.0 {
                    snapshot.append_color(color, &graphene::Rect::new(rect.0, rect.1, rect.2, rect.3));
                }
            };
            let tile = TILE;
            let mut y = 0.0;
            while y < height {
                let y1 = (y + tile).min(height);
                let mut x = 0.0;
                while x < width {
                    let x1 = (x + tile).min(width);
                    let (hl, ht) = (left.clamp(x, x1), top.clamp(y, y1));
                    let (hr, hb) = (right.clamp(x, x1), bottom.clamp(y, y1));
                    if hl >= hr || ht >= hb {
                        fill((x, y, x1 - x, y1 - y), &dim);
                    } else {
                        fill((x, y, x1 - x, ht - y), &dim);
                        fill((x, hb, x1 - x, y1 - hb), &dim);
                        fill((x, ht, hl - x, hb - ht), &dim);
                        fill((hr, ht, x1 - hr, hb - ht), &dim);
                    }
                    x = x1;
                }
                y = y1;
            }
            let outline = gdk::RGBA::new(0.0, 0.0, 0.0, 0.45);
            let edge = gdk::RGBA::new(1.0, 1.0, 1.0, 0.95);
            for (ring, color) in [(1.0, &outline), (0.0, &edge)] {
                let (x, y) = (left - ring, top - ring);
                let (w, h) = (right - left + ring * 2.0, bottom - top + ring * 2.0);
                fill((x, y, w, 1.0), color);
                fill((x, y + h - 1.0, w, 1.0), color);
                fill((x, y + 1.0, 1.0, h - 2.0), color);
                fill((x + w - 1.0, y + 1.0, 1.0, h - 2.0), color);
            }
        }
    }
}

glib::wrapper! {
    /// Dims the frozen frame outside a selection and rings it, as scene-graph nodes, so
    /// resizing the selection damages only the strips that moved and needs no relayout.
    pub struct Dimmer(ObjectSubclass<imp::Dimmer>) @extends gtk::Widget, @implements gtk::Buildable, gtk::ConstraintTarget;
}

impl Dimmer {
    pub fn new() -> Self {
        let dimmer: Self = glib::Object::new();
        dimmer.set_can_target(false);
        dimmer.set_can_focus(false);
        dimmer.set_hexpand(true);
        dimmer.set_vexpand(true);
        dimmer
    }

    /// `None` dims everything; `Some((left, top, right, bottom))` leaves that box clear.
    pub fn set_hole(&self, hole: Option<(i32, i32, i32, i32)>) {
        let hole = hole.map(|(l, t, r, b)| (l as f32, t as f32, r as f32, b as f32));
        if self.imp().hole.replace(hole) != hole {
            self.queue_draw();
        }
    }
}
