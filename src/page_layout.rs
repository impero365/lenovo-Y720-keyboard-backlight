//! Lays out the window's page so it looks right at any size.
//!
//! The keyboard keeps its aspect ratio, so its size is set by whichever runs
//! out first: the width beside the color column, or the height left under the
//! header once the Brightness and Effect rows are counted. Every other part
//! takes the keyboard's width, so all the edges line up. Spare room in either
//! direction goes around the whole group, which stays centered.
//!
//! Once the keyboard would be wider than `REFERENCE_KEYBOARD`, the whole page
//! is zoomed instead, up to `MAX_ZOOM`: text, buttons, and colors grow with
//! the keyboard. GTK applies the same transform to input, so the click
//! targets stay on the controls.

use std::cell::RefCell;

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{Orientation, SizeRequestMode};

/// Space between the parts, across and down.
pub const GAP: i32 = 6;
/// Past this height the keys only get bigger, not easier to use.
pub const MAX_KEYBOARD_HEIGHT: f64 = 380.0;

/// The page's parts, in the order they are stacked.
pub struct Parts {
    /// Full-width rows above the keyboard: title, profile bar, notice.
    pub above: Vec<gtk::Widget>,
    pub keyboard: gtk::Widget,
    /// The Brightness and Effect rows under the keyboard.
    pub rows: gtk::Widget,
    /// The color column beside the keyboard and the rows.
    pub colors: gtk::Widget,
    /// Keyboard height divided by its width.
    pub aspect: f64,
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct PageLayout {
        pub parts: RefCell<Option<Parts>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PageLayout {
        const NAME: &'static str = "Y720PageLayout";
        type Type = super::PageLayout;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for PageLayout {}

    impl LayoutManagerImpl for PageLayout {
        fn request_mode(&self, _widget: &gtk::Widget) -> SizeRequestMode {
            SizeRequestMode::HeightForWidth
        }

        fn measure(
            &self,
            _widget: &gtk::Widget,
            orientation: Orientation,
            for_size: i32,
        ) -> (i32, i32, i32, i32) {
            let parts = self.parts.borrow();
            let Some(parts) = parts.as_ref() else {
                return (0, 0, -1, -1);
            };
            let m = Measured::of(parts);
            if orientation == Orientation::Horizontal {
                let natural = m.cluster_width(m.max_keyboard_width(parts.aspect));
                return (m.min_cluster, natural.max(m.min_cluster), -1, -1);
            }
            let width = if for_size < 0 { m.min_cluster } else { for_size };
            let at = |keyboard: i32| {
                let cluster = m.cluster_width(keyboard);
                above_height(parts, cluster) + m.body_height(keyboard, parts.aspect)
            };
            let wide = m
                .width_limit(width)
                .min(m.max_keyboard_width(parts.aspect))
                .max(m.min_keyboard);
            (at(m.min_keyboard), at(wide), -1, -1)
        }

        fn allocate(&self, _widget: &gtk::Widget, width: i32, height: i32, _baseline: i32) {
            let parts = self.parts.borrow();
            let Some(parts) = parts.as_ref() else {
                return;
            };
            let m = Measured::of(parts);

            // Past the reference size the whole page is drawn bigger: lay it
            // out in a smaller box, then scale every part by `zoom`.
            let reference = REFERENCE_KEYBOARD.max(m.min_keyboard);
            let reference_width = m.cluster_width(reference);
            let reference_height = above_height(parts, reference_width)
                + m.body_height(reference, parts.aspect);
            let zoom = zoom_for(
                f64::from(width) / f64::from(reference_width),
                f64::from(height) / f64::from(reference_height),
            );
            let width = (f64::from(width) / zoom).floor() as i32;
            let height = (f64::from(height) / zoom).floor() as i32;
            let place = |part: &gtk::Widget, x: i32, y: i32, w: i32, h: i32| {
                let at = gtk::graphene::Point::new(x as f32 * zoom as f32, y as f32 * zoom as f32);
                let transform = gtk::gsk::Transform::new()
                    .translate(&at)
                    .scale(zoom as f32, zoom as f32);
                part.allocate(w, h, -1, Some(transform));
            };

            // The notice wraps, so the height above depends on the width the
            // group ends up with. Two rounds settle it.
            let mut keyboard = m
                .width_limit(width)
                .min(m.max_keyboard_width(parts.aspect))
                .max(m.min_keyboard);
            let mut above = 0;
            for _ in 0..2 {
                above = above_height(parts, m.cluster_width(keyboard));
                keyboard = fit_keyboard(&Fit {
                    width,
                    height: height - above,
                    beside: m.beside(),
                    rows: m.rows_gap(),
                    aspect: parts.aspect,
                    min_width: m.min_keyboard,
                    max_height: MAX_KEYBOARD_HEIGHT,
                });
            }

            let cluster = m.cluster_width(keyboard);
            let keyboard_height = keyboard_height(keyboard, parts.aspect);
            let body = m.body_height(keyboard, parts.aspect);
            let x = ((width - cluster) / 2).max(0);
            let mut y = ((height - above - body) / 2).max(0);

            for part in parts.above.iter().filter(|part| part.should_layout()) {
                let (_, h, _, _) = part.measure(Orientation::Vertical, cluster);
                place(part, x, y, cluster, h);
                y += h + GAP;
            }
            place(&parts.keyboard, x, y, keyboard, keyboard_height);
            if m.rows > 0 {
                place(&parts.rows, x, y + keyboard_height + GAP, keyboard, m.rows);
            } else if parts.rows.should_layout() {
                place(&parts.rows, x, y, keyboard, 0);
            }
            if parts.colors.should_layout() {
                place(&parts.colors, x + keyboard + GAP, y, m.colors_width, body);
            }
        }
    }
}

/// Keyboard width at which the page is drawn at its own size. Bigger
/// windows zoom the whole page.
pub const REFERENCE_KEYBOARD: i32 = 900;
/// The page is never drawn more than this much bigger.
pub const MAX_ZOOM: f64 = 1.5;

/// `across` and `down` are how many times the window is bigger than the
/// reference page in each direction.
/// Everything grows together, so the page keeps its proportions.
pub fn zoom_for(across: f64, down: f64) -> f64 {
    across.min(down).clamp(1.0, MAX_ZOOM)
}

glib::wrapper! {
    pub struct PageLayout(ObjectSubclass<imp::PageLayout>) @extends gtk::LayoutManager;
}

impl PageLayout {
    pub fn new(parts: Parts) -> Self {
        let layout: Self = glib::Object::new();
        *layout.imp().parts.borrow_mut() = Some(parts);
        layout
    }
}

/// Sizes of the parts that do not depend on the window.
struct Measured {
    colors_width: i32,
    colors_height: i32,
    /// Height of the Brightness and Effect rows; 0 when they are hidden.
    rows: i32,
    min_keyboard: i32,
    min_cluster: i32,
}

impl Measured {
    fn of(parts: &Parts) -> Self {
        let (colors_width, colors_height) = if parts.colors.should_layout() {
            let (_, w, _, _) = parts.colors.measure(Orientation::Horizontal, -1);
            let (h, _, _, _) = parts.colors.measure(Orientation::Vertical, w);
            (w, h)
        } else {
            (0, 0)
        };
        let (rows_width, rows) = if parts.rows.should_layout() {
            let (w, _, _, _) = parts.rows.measure(Orientation::Horizontal, -1);
            let (h, _, _, _) = parts.rows.measure(Orientation::Vertical, w);
            (w, h)
        } else {
            (0, 0)
        };
        let above_width = parts
            .above
            .iter()
            .filter(|part| part.should_layout())
            .map(|part| part.measure(Orientation::Horizontal, -1).0)
            .max()
            .unwrap_or(0);
        let beside = if colors_width > 0 { colors_width + GAP } else { 0 };
        // The keyboard is never narrower than the rows under it, and the
        // whole group is never narrower than the title or the profile bar.
        let min_keyboard = rows_width.max(above_width - beside).max(160);
        Self {
            colors_width,
            colors_height,
            rows,
            min_keyboard,
            min_cluster: min_keyboard + beside,
        }
    }

    fn beside(&self) -> i32 {
        if self.colors_width > 0 { self.colors_width + GAP } else { 0 }
    }

    fn rows_gap(&self) -> i32 {
        if self.rows > 0 { self.rows + GAP } else { 0 }
    }

    fn cluster_width(&self, keyboard: i32) -> i32 {
        keyboard + self.beside()
    }

    fn width_limit(&self, width: i32) -> i32 {
        width - self.beside()
    }

    fn max_keyboard_width(&self, aspect: f64) -> i32 {
        (MAX_KEYBOARD_HEIGHT / aspect).floor() as i32
    }

    fn body_height(&self, keyboard: i32, aspect: f64) -> i32 {
        (keyboard_height(keyboard, aspect) + self.rows_gap()).max(self.colors_height)
    }
}

/// Height of the title, profile bar, and notice, with the gap under each.
fn above_height(parts: &Parts, width: i32) -> i32 {
    parts
        .above
        .iter()
        .filter(|part| part.should_layout())
        .map(|part| part.measure(Orientation::Vertical, width).0 + GAP)
        .sum()
}

fn keyboard_height(width: i32, aspect: f64) -> i32 {
    (f64::from(width) * aspect).round() as i32
}

/// What the keyboard has to fit into.
pub struct Fit {
    /// Page width.
    pub width: i32,
    /// Page height left under the title, profile bar, and notice.
    pub height: i32,
    /// Width taken beside the keyboard: the color column and its gap.
    pub beside: i32,
    /// Height taken under the keyboard: the rows and their gap.
    pub rows: i32,
    pub aspect: f64,
    /// Below this the rows under the keyboard would not fit; the page
    /// scrolls instead.
    pub min_width: i32,
    pub max_height: f64,
}

/// Keyboard width: as wide as the page allows, unless the page is too short,
/// then as tall as it allows. Never below `min_width`.
pub fn fit_keyboard(fit: &Fit) -> i32 {
    let by_width = f64::from(fit.width - fit.beside);
    let by_height = f64::from(fit.height - fit.rows) / fit.aspect;
    let by_cap = fit.max_height / fit.aspect;
    let width = by_width.min(by_height).min(by_cap).floor() as i32;
    width.max(fit.min_width)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fit(width: i32, height: i32) -> Fit {
        Fit {
            width,
            height,
            beside: 70,
            rows: 96,
            aspect: 0.35,
            min_width: 560,
            max_height: 380.0,
        }
    }

    #[test]
    fn wide_short_window_sizes_by_height() {
        // 400 - 96 = 304 tall, so 304 / 0.35 = 868 wide, not 1130.
        assert_eq!(fit_keyboard(&fit(1200, 400)), 868);
    }

    #[test]
    fn narrow_tall_window_sizes_by_width() {
        assert_eq!(fit_keyboard(&fit(800, 900)), 730);
    }

    #[test]
    fn large_window_stops_at_the_cap() {
        assert_eq!(fit_keyboard(&fit(2000, 1400)), 1085);
    }

    #[test]
    fn zoom_starts_past_the_reference_and_stops_at_the_cap() {
        assert_eq!(zoom_for(0.8, 2.0), 1.0);
        assert_eq!(zoom_for(1.2, 1.4), 1.2);
        assert_eq!(zoom_for(3.0, 3.0), MAX_ZOOM);
    }

    #[test]
    fn tiny_window_keeps_the_rows_usable() {
        assert_eq!(fit_keyboard(&fit(500, 200)), 560);
    }
}
