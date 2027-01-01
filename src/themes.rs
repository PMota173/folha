//! Choosing a theme: each one is a book on the shelf, in its own colors, and the one in hand opens to show the app.

use std::{cell::{Cell, RefCell}, rc::{Rc, Weak}};

use gtk4::{self as gtk, gdk, glib, graphene, prelude::*};

use crate::{
    home::Sample,
    lang::tr,
    panel::{self, foot, header},
    pen::{self, Canvas, Pattern, Pen, Side},
    ruler,
    shelf::{BOARD, draw_board, load_cover},
    theme::{self, Theme},
};

const SPINE: f32 = 46.0;
const GAP: f32 = 5.0;
/// Widest an open one gets, and its height for each unit of width.
const OPEN: f32 = 768.0;
const SHAPE: f32 = 0.62;
const EDGE: f32 = 28.0;
/// Room under the books for the board and the name.
const UNDER: f32 = BOARD as f32 + 70.0;
/// Time the way to the next one falls to a third in, in microseconds.
const PACE: f32 = 65_000.0;
pub const COATS: [Option<Pattern>; 5] = [Some(Pattern::Hatch), Some(Pattern::Dots), Some(Pattern::Columns), None, Some(Pattern::Lines)];

pub struct Picker {
    pub widget: gtk::Box,
    canvas: Canvas,
    hint: gtk::Label,
    themes: RefCell<Vec<Theme>>,
    /// The one in hand, and where the shelf is on its way to it.
    chosen: Cell<usize>,
    at: Cell<f32>,
    moving: Cell<bool>,
    /// The one in use when the shelf was opened.
    before: Cell<usize>,
    sample: RefCell<Sample>,
    /// In black and white, to take any theme's colors.
    cover: RefCell<Option<gdk::Texture>>,
    done: Box<dyn Fn()>,
}

impl Picker {
    /// `done` is called when one is kept with the mouse.
    pub fn new(done: impl Fn() + 'static) -> Rc<Self> {
        let widget = gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes(["panel", "themes"]).visible(false).build();
        let canvas = Canvas::new(-1, 160);
        canvas.set_vexpand(true);
        canvas.set_overflow(gtk::Overflow::Hidden);
        let hint = foot("status");
        widget.append(&header("Theme").0);
        widget.append(&canvas);
        widget.append(&hint);
        let picker = Rc::new(Picker {
            widget, canvas, hint,
            themes: RefCell::default(),
            chosen: Cell::new(0),
            at: Cell::new(0.0),
            moving: Cell::new(false),
            before: Cell::new(0),
            sample: RefCell::default(),
            cover: RefCell::default(),
            done: Box::new(done),
        });
        let weak = Rc::downgrade(&picker);
        picker.canvas.set_draw(move |pen, width, height| {
            weak.upgrade().inspect(|picker| picker.draw(pen, width, height));
        });
        let click = gtk::GestureClick::new();
        let weak = Rc::downgrade(&picker);
        click.connect_released(move |_, _, x, _| {
            let Some(picker) = weak.upgrade() else { return };
            let (width, height) = (picker.canvas.width() as f32, picker.canvas.height() as f32);
            let places = places(picker.at.get(), theme::NAMES.len(), width, open_size(width, height).0);
            let hit = places.iter().position(|(from, wide)| (*from..from + wide + GAP).contains(&(x as f32)));
            match hit {
                Some(i) if i == picker.chosen.get() => (picker.done)(),
                Some(i) => picker.go(i),
                None => {}
            }
        });
        picker.canvas.add_controller(click);
        picker
    }

    pub fn show(self: &Rc<Self>, sample: Sample) {
        self.read_again();
        let chosen = theme::chosen();
        self.before.set(chosen);
        self.at.set(chosen as f32);
        self.cover.take();
        if let Some(path) = &sample.path {
            let weak = Rc::downgrade(self);
            load_cover(path, Theme::plain(), -1, (OPEN * SHAPE / 2.0) as i32, move |cover| {
                weak.upgrade().inspect(|picker| {
                    picker.cover.replace(cover);
                    picker.canvas.queue_draw();
                });
            });
        }
        self.sample.replace(sample);
        self.hint.set_markup(&panel::hint(tr("← → choose · enter keeps it · esc back")));
        self.widget.set_visible(true);
        self.go(chosen);
    }

    /// The ones that aren't fixed may have other colors now.
    pub fn read_again(&self) {
        self.themes.replace(theme::NAMES.iter().map(|name| Theme::named(name)).collect());
        self.canvas.queue_draw();
    }

    pub fn is_open(&self) -> bool {
        self.widget.is_visible()
    }

    pub fn step(self: &Rc<Self>, step: isize) {
        self.go(self.chosen.get().saturating_add_signed(step).min(theme::NAMES.len() - 1));
    }

    /// Back to the one in use before.
    pub fn give_up(&self) {
        theme::choose(self.before.get());
        theme::paint();
    }

    pub fn before(&self) -> usize {
        self.before.get()
    }

    pub fn say(&self, text: &str) {
        self.hint.set_text(text);
    }

    /// The whole app wears each one on the way.
    fn go(self: &Rc<Self>, i: usize) {
        self.chosen.set(i);
        theme::choose(i);
        theme::paint();
        self.canvas.update_property(&[gtk::accessible::Property::Label(&format!("{} {}", self.name(), theme::about(i)))]);
        if !self.canvas.settings().is_gtk_enable_animations() || !self.canvas.is_mapped() {
            self.at.set(i as f32);
            return self.canvas.queue_draw();
        }
        if self.moving.replace(true) {
            return;
        }
        let (weak, last): (Weak<Self>, _) = (Rc::downgrade(self), Cell::new(None));
        self.canvas.add_tick_callback(move |canvas, clock| {
            let Some(picker) = weak.upgrade() else { return glib::ControlFlow::Break };
            let now = clock.frame_time();
            let passed = (now - last.replace(Some(now)).unwrap_or(now)) as f32;
            let (at, to) = (picker.at.get(), picker.chosen.get() as f32);
            let next = to + (at - to) * (-passed / PACE).exp();
            let there = (next - to).abs() < 0.003;
            picker.at.set(if there { to } else { next });
            canvas.queue_draw();
            if !there {
                return glib::ControlFlow::Continue;
            }
            picker.moving.set(false);
            glib::ControlFlow::Break
        });
    }

    fn name(&self) -> String {
        let i = self.chosen.get();
        let used = if i == self.before.get() { format!("  [{}]", tr("in use")) } else { String::new() };
        format!("{}{used}", tr(theme::NAMES[i]))
    }

    fn draw(&self, pen: &Pen, width: f32, height: f32) {
        let (wide, tall) = open_size(width, height);
        let foot = ((height + tall - UNDER) / 2.0).round();
        let at = self.at.get();
        for (i, (x, room)) in places(at, theme::NAMES.len(), width, wide).into_iter().enumerate() {
            if x + room < 0.0 || x > width {
                continue;
            }
            let themes = self.themes.borrow();
            let Some(theme) = themes.get(i) else { return };
            let pen = pen.wearing(theme);
            let open = openness(at, i);
            let top = foot - tall * (1.0 - [0.0, 0.05, 0.02, 0.08, 0.03][i % 5] * (1.0 - open));
            let bounds = graphene::Rect::new(x.round(), top.round(), room.round(), foot - top.round());
            pen.snapshot.push_clip(&bounds);
            pen.snapshot.save();
            pen.snapshot.translate(&graphene::Point::new(bounds.x(), bounds.y()));
            if open < 1.0 {
                draw_spine(&pen, tr(theme::NAMES[i]), COATS[i % COATS.len()], bounds.width(), bounds.height());
            }
            if open > 0.0 {
                pen.snapshot.push_opacity(f64::from((open * 1.5).min(1.0)));
                self.draw_app(&pen, theme, wide, tall);
                pen.snapshot.pop();
            }
            pen.frame_in(0.0, 0.0, bounds.width(), bounds.height(), 2.0, if pen.rich { &pen.accent } else { &pen.ink });
            pen.snapshot.restore();
            pen.snapshot.pop();
        }
        draw_board(pen, foot, width);
        pen.write(&self.name(), width / 2.0, foot + BOARD as f32 + 12.0, 26.0, true, Side::Middle, &pen.bright);
        pen.write(&theme::about(self.chosen.get()), width / 2.0, foot + BOARD as f32 + 46.0, 15.0, false, Side::Middle, &pen.secondary(0.65));
    }

    /// The reader's own shelf and a piece of a page.
    fn draw_app(&self, pen: &Pen, theme: &Theme, width: f32, height: f32) {
        pen.fill(0.0, 0.0, width, height, &pen.paper);
        let sample = self.sample.borrow();
        let room = width - 2.0 * EDGE;
        let mut y = EDGE;
        // In a small window the page says more than the shelf.
        if !sample.title.is_empty() && height > 260.0 {
            let tall = (height * 0.46).round();
            pen.snapshot.push_clip(&graphene::Rect::new(0.0, 0.0, width, tall + 12.0));
            pen.snapshot.save();
            pen.snapshot.translate(&graphene::Point::new(EDGE, 12.0));
            let cover = self.cover.borrow();
            (sample.shelf)(pen, cover.as_ref().map(|cover| (cover, theme)), room, tall);
            pen.snapshot.restore();
            pen.snapshot.pop();
            draw_board(pen, tall + 12.0, width);
            y = tall + 12.0 + BOARD as f32 + 10.0;
            pen.paragraph_in(&sample.title, EDGE, y, room - 70.0, 1, 22.0, true, &pen.bright);
            pen.write(&format!("{:.0}%", sample.percent), width - EDGE, y + 3.0, 17.0, true, Side::Right, &pen.accent_text);
            y += 36.0;
            pen.snapshot.save();
            pen.snapshot.translate(&graphene::Point::new(0.0, y));
            ruler::draw(pen, EDGE, room, 16.0, &sample.blocks, sample.percent, false);
            pen.snapshot.restore();
            y += 44.0;
        }
        let lines = ((height - y - EDGE / 2.0) / 23.0) as i32;
        if lines > 0 {
            pen.paragraph(tr(crate::app::SAMPLE_TEXT), EDGE, y, room, lines, 17.0, false);
        }
    }
}

const SMALL: (f32, f32) = (15.0, 4.0);
const SMALL_OPEN: f32 = 30.0;

/// The themes in a row of the settings: small books in their own colors, with the one in use open.
pub fn small_shelf() -> Canvas {
    let (wide, gap) = SMALL;
    let chosen = theme::chosen();
    let place = move |i: usize| i as f32 * (wide + gap) + if i > chosen { SMALL_OPEN - wide } else { 0.0 };
    let shelf = Canvas::new((place(theme::NAMES.len()) - gap) as i32, 32);
    shelf.set_valign(gtk::Align::Center);
    shelf.set_draw(move |pen, _, height| {
        for i in 0..theme::NAMES.len() {
            let open = i == chosen;
            let top = if open { 0.0 } else { 5.0 + [0.0, 3.0, 1.0, 5.0, 2.0][i % 5] };
            draw_small(pen, i, open, (place(i), top, if open { SMALL_OPEN } else { wide }, height - top));
        }
    });
    let click = gtk::GestureClick::new();
    // Or the row would open too.
    click.connect_pressed(|click, _, _, _| _ = click.set_state(gtk::EventSequenceState::Claimed));
    click.connect_released(move |click, _, x, _| {
        let hit = (0..theme::NAMES.len()).rfind(|i| place(*i) <= x as f32).unwrap_or(0);
        click.widget().inspect(|shelf| panel::press(shelf, &[&format!("set 0 {hit}")]));
    });
    shelf.add_controller(click);
    shelf.set_cursor_from_name(Some("pointer"));
    shelf
}

/// A theme as a small book in its own colors, showing a page with a few lines if open. The place is x, y, width and height.
pub fn draw_small(pen: &Pen, i: usize, open: bool, (x, y, width, height): (f32, f32, f32, f32)) {
    let pen = pen.wearing(&Theme::named(theme::NAMES[i]));
    pen.fill(x, y, width, height, &pen.paper);
    if open {
        for line in 0..4 {
            let color = if line == 0 && pen.rich { &pen.accent } else { &pen.ink };
            pen.fill(x + 6.0, y + 8.0 + line as f32 * 5.0, if line == 3 { (width - 12.0) / 2.0 } else { width - 12.0 }, 2.0, color);
        }
        if pen.rich && !pen.series.is_empty() {
            let swatches = pen.series.len().min(4);
            let step = (width - 2.0) / swatches as f32;
            for s in 0..swatches {
                pen.fill(x + 1.0 + s as f32 * step, y + height - 4.0, step, 3.0, &pen.series[s]);
            }
        }
    } else if pen.rich {
        let cloth = pen::mix(pen.surface, pen.accent, 0.22);
        pen.fill(x, y, width, height, &cloth);
        COATS[i % COATS.len()].inspect(|coat| pen.pattern_in(*coat, x, y + 6.0, width, height - 6.0, pen.accent, cloth));
    } else {
        COATS[i % COATS.len()].inspect(|coat| pen.pattern(*coat, x, y + 6.0, width, height - 6.0));
    }
    pen.frame_in(x, y, width, height, 1.0, if pen.rich { &pen.accent } else { &pen.ink });
}

/// As many books as there are, or as fit, on a board.
pub fn draw_books(pen: &Pen, x: f32, y: f32, room: f32, tall: f32, count: usize) {
    let mut left = x + 6.0;
    for i in 0..count {
        let (wide, high) = (24.0 + (i * 7 % 19) as f32, tall * (0.72 + (i * 17 % 27) as f32 / 100.0));
        if left + wide > x + room {
            break;
        }
        let color = pen.series_color(i);
        let cloth = if pen.rich { pen::mix(pen.surface, color, 0.16) } else { pen.paper };
        let coat_fg = if pen.rich { pen::mix(cloth, color, 0.52) } else { pen.ink };
        pen.fill(left, y + tall - high, wide, high, &cloth);
        COATS[i % COATS.len()].inspect(|coat| pen.pattern_in(*coat, left, y + tall - high, wide, high, coat_fg, cloth));
        pen.frame_in(left, y + tall - high, wide, high, 2.0, if pen.rich { &color } else { &pen.ink });
        left += wide + 4.0;
    }
    pen.fill(x, y + tall, room, 6.0, if pen.rich { &pen.accent } else { &pen.ink });
}

/// Width and height of the open one.
fn open_size(width: f32, height: f32) -> (f32, f32) {
    let wide = OPEN.min(width * if width < 700.0 { 0.66 } else { 0.56 });
    let tall = (wide * SHAPE).min(height - UNDER).max(40.0);
    (wide.round(), tall.round())
}

/// From a spine, 0, to open, 1.
pub fn openness(at: f32, i: usize) -> f32 {
    (1.0 - (i as f32 - at).abs()).max(0.0)
}

/// Where each one starts and how wide it is, with the one in hand in the middle.
fn places(at: f32, count: usize, width: f32, wide: f32) -> Vec<(f32, f32)> {
    let mut x = 0.0;
    let mut places: Vec<_> = (0..count)
        .map(|i| {
            let room = SPINE + (wide - SPINE) * openness(at, i);
            x += room + GAP;
            (x - room - GAP, room)
        })
        .collect();
    let middle = |i: usize| places[i.min(count - 1)].0 + places[i.min(count - 1)].1 / 2.0;
    let (from, to) = (middle(at as usize), middle(at as usize + 1));
    let shift = width / 2.0 - (from + (to - from) * at.fract());
    places.iter_mut().for_each(|place| place.0 += shift);
    places
}

pub fn draw_spine(pen: &Pen, name: &str, coat: Option<Pattern>, width: f32, height: f32) {
    let cloth = if pen.rich { pen::mix(pen.surface, pen.accent, 0.16) } else { pen.paper };
    let coat_fg = if pen.rich { pen::mix(cloth, pen.accent, 0.55) } else { pen.ink };
    pen.fill(0.0, 0.0, width, height, &cloth);
    coat.inspect(|coat| pen.pattern_in(*coat, 0.0, 0.0, width, height, coat_fg, cloth));
    if name.is_empty() {
        return;
    }
    let name = pen.layout(name, 16.0, true);
    let (long, across) = (name.pixel_size().0 as f32, name.pixel_size().1 as f32);
    let x = (width - across) / 2.0;
    pen.fill(x - 4.0, 18.0, across + 8.0, long + 18.0, &pen.paper);
    pen.frame_in(x - 4.0, 18.0, across + 8.0, long + 18.0, 1.0, if pen.rich { &pen.accent } else { &pen.ink });
    pen.put_down_in(&name, x + across, 27.0, &pen.bright);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_one_in_hand_is_open_in_the_middle() {
        for at in [0, 6, 14] {
            let places = places(at as f32, 15, 1000.0, 560.0);
            assert_eq!(places[at], (220.0, 560.0));
            assert!(places.iter().enumerate().all(|(i, place)| i == at || place.1 == SPINE));
        }
        // Halfway, two are half open and the seam is in the middle.
        let places = places(3.5, 15, 1000.0, 560.0);
        assert_eq!(places[3].1, places[4].1);
        assert!((places[3].0 + places[3].1 + GAP / 2.0 - 500.0).abs() < 0.01);
    }
}
