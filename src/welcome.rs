//! The first opening: each step is a book on a shelf, and the one in hand is open.

use std::{cell::{Cell, RefCell}, rc::{Rc, Weak}};

use gtk4::{self as gtk, gdk, glib, graphene, gsk, pango, prelude::*};

use crate::{
    app::SAMPLE_TEXT,
    lang::tr,
    panel::{foot, hint, in_vim},
    pen::{self, Canvas, Pattern, Pen, Side},
    poster::plural,
    ruler::{self, Block},
    shelf::{BOARD, draw_board},
    theme,
    themes::{COATS, draw_books, draw_small, draw_spine, openness},
};

/// What only the app can do.
pub enum Act {
    Theme(usize),
    Folder,
    Classic,
    Assistant,
    Done,
}

/// What a click does.
#[derive(Clone, Copy)]
enum Spot {
    Key(gdk::Key),
    Theme(usize),
    Step(usize),
}

const NAMES: [&str; 5] = ["folha", "Theme", "Books", "Keys", "Help"];
const THEME: usize = 1;
const BOOKS: usize = 2;
const KEYS: usize = 3;
const HELP: usize = 4;
/// How much shorter than the open one each is.
const SHORT: [f32; 5] = [0.1, 0.16, 0.06, 0.2, 0.12];
/// "Yours" makes a file, so it is only in the settings.
const THEMES: usize = theme::NAMES.len() - 1;
const EDGE: f32 = 28.0;
/// Time the way to the next step falls to a third in, in milliseconds.
const PACE: f32 = 65.0;
/// When the first book starts to fall, how long each takes, and the time between two.
const FALL: (f32, f32, f32) = (380.0, 460.0, 90.0);
const LIFT: (f32, f32) = (240.0, 40.0);

pub struct Welcome {
    pub widget: gtk::Box,
    canvas: Canvas,
    foot: gtk::Label,
    step: Cell<usize>,
    /// Where the shelf is on its way to the step.
    at: Cell<f32>,
    /// Milliseconds since the books began to fall or, if leaving, to go.
    age: Cell<f32>,
    leaving: Cell<bool>,
    moving: Cell<bool>,
    books: RefCell<(usize, String)>,
    /// The assistant that is here. Without one there is no last step.
    helper: Cell<Option<&'static str>>,
    second_page: Cell<bool>,
    picked: Cell<bool>,
    listing: Cell<bool>,
    /// Which of the keys to try were tried.
    tried: Cell<[bool; 3]>,
    loading: Cell<bool>,
    spots: RefCell<Vec<(graphene::Rect, Spot)>>,
    act: Box<dyn Fn(Act)>,
}

impl Welcome {
    pub fn new(act: impl Fn(Act) + 'static) -> Rc<Self> {
        let widget = gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes(["panel", "welcome"]).visible(false).build();
        let canvas = Canvas::new(-1, 160);
        canvas.set_vexpand(true);
        canvas.set_overflow(gtk::Overflow::Hidden);
        canvas.set_focusable(true);
        let foot = foot("status");
        widget.append(&canvas);
        widget.append(&foot);
        let this = Rc::new(Welcome {
            widget, canvas, foot,
            step: Cell::default(),
            at: Cell::default(),
            age: Cell::default(),
            leaving: Cell::default(),
            moving: Cell::default(),
            books: RefCell::default(),
            helper: Cell::default(),
            second_page: Cell::default(),
            picked: Cell::default(),
            listing: Cell::default(),
            tried: Cell::default(),
            loading: Cell::default(),
            spots: RefCell::default(),
            act: Box::new(act),
        });
        let weak = Rc::downgrade(&this);
        this.canvas.set_draw(move |pen, width, height| {
            weak.upgrade().inspect(|this| this.draw(pen, width, height));
        });
        let click = gtk::GestureClick::new();
        let weak = Rc::downgrade(&this);
        click.connect_released(move |_, _, x, y| {
            let Some(this) = weak.upgrade() else { return };
            match this.spot(x, y) {
                Some(Spot::Key(key)) => _ = this.key(key),
                Some(Spot::Theme(i)) => this.wear(i),
                Some(Spot::Step(i)) if this.is_still() => this.go(i),
                _ => {}
            }
        });
        this.canvas.add_controller(click);
        let motion = gtk::EventControllerMotion::new();
        let weak = Rc::downgrade(&this);
        motion.connect_motion(move |_, x, y| {
            weak.upgrade().inspect(|this| this.canvas.set_cursor_from_name(this.spot(x, y).map(|_| "pointer")));
        });
        this.canvas.add_controller(motion);
        this
    }

    fn spot(&self, x: f64, y: f64) -> Option<Spot> {
        let point = graphene::Point::new(x as f32, y as f32);
        self.spots.borrow().iter().rev().find(|(place, _)| place.contains_point(&point)).map(|(_, spot)| *spot)
    }

    pub fn is_open(&self) -> bool {
        self.widget.is_visible()
    }

    pub fn show(self: &Rc<Self>, helper: Option<&'static str>) {
        self.helper.set(helper);
        self.step.set(0);
        self.at.set(0.0);
        self.age.set(0.0);
        self.leaving.set(false);
        self.second_page.set(false);
        self.picked.set(false);
        self.listing.set(false);
        self.tried.set([false; 3]);
        self.widget.set_visible(true);
        self.canvas.grab_focus();
        self.write();
        self.run();
    }

    /// How many books there are, and the folder they are in.
    pub fn set_books(&self, count: usize, folder: String) {
        self.books.replace((count, folder));
        self.write();
    }

    /// Whether the free book is on its way.
    pub fn set_loading(&self, loading: bool) {
        self.loading.set(loading);
        self.write();
    }

    fn steps(&self) -> usize {
        if self.helper.get().is_some() { NAMES.len() } else { HELP }
    }

    /// Whether all the books have landed.
    fn is_still(&self) -> bool {
        !self.leaving.get() && self.age.get() >= FALL.0 + FALL.1 + FALL.2 * (self.steps() - 1) as f32
    }

    /// False if the key is the window's.
    pub fn key(self: &Rc<Self>, key: gdk::Key) -> bool {
        use gdk::Key;
        if key == Key::q {
            return false;
        }
        if self.leaving.get() {
            return true;
        }
        // Whoever is in a hurry doesn't wait for the books.
        if !self.is_still() && key != Key::Escape {
            self.age.set(f32::MAX);
            self.canvas.queue_draw();
            return true;
        }
        let step = self.step.get();
        match key {
            Key::Escape => self.leave(),
            Key::Return | Key::KP_Enter if step + 1 == self.steps() => self.leave(),
            Key::Return | Key::KP_Enter => self.go(step + 1),
            Key::BackSpace => self.go(step.saturating_sub(1)),
            Key::Left if step == THEME => self.wear(theme::chosen().saturating_sub(1)),
            Key::Right if step == THEME => self.wear(theme::chosen() + 1),
            Key::o if step == BOOKS => (self.act)(Act::Folder),
            Key::c if step == BOOKS && self.books.borrow().0 == 0 && !self.loading.get() => (self.act)(Act::Classic),
            Key::Left | Key::Right if step == KEYS => {
                self.second_page.set(!self.second_page.get());
                self.picked.set(false);
                self.listing.set(false);
                self.tried_one(0);
            }
            Key::v if step == KEYS => {
                self.picked.set(!self.picked.get() || self.listing.get());
                self.listing.set(false);
                self.tried_one(1);
            }
            Key::question if step == KEYS => {
                self.listing.set(!self.listing.get());
                self.tried_one(2);
            }
            Key::a if step == HELP => (self.act)(Act::Assistant),
            _ => {}
        }
        true
    }

    fn tried_one(&self, i: usize) {
        let mut tried = self.tried.get();
        tried[i] = true;
        self.tried.set(tried);
        self.write();
    }

    fn wear(&self, i: usize) {
        if i < THEMES && i != theme::chosen() {
            (self.act)(Act::Theme(i));
            self.write();
        }
    }

    fn go(self: &Rc<Self>, step: usize) {
        self.step.set(step);
        self.write();
        self.run();
    }

    fn leave(self: &Rc<Self>) {
        self.leaving.set(true);
        self.age.set(0.0);
        self.run();
    }

    /// The keys that work now, and the page for who can't see it.
    fn write(&self) {
        let step = self.step.get();
        let mut keys = match step {
            THEME => vec![tr("← → change")],
            BOOKS if self.books.borrow().0 == 0 && !self.loading.get() => vec![tr("c gets a free classic"), tr("o another folder")],
            BOOKS => vec![tr("o another folder")],
            KEYS => vec![tr("→ turns the page"), tr("v picks a passage"), tr("? lists the keys")],
            HELP => vec![tr("a opens it")],
            _ => vec![],
        };
        let last = step + 1 == self.steps();
        keys.insert(0, if step == 0 { tr("enter begins") } else if last { tr("enter finishes") } else { tr("enter goes on") });
        if step > 0 {
            keys.push(tr("backspace back"));
        }
        keys.push(tr("esc skips it all"));
        self.foot.set_markup(&hint(&keys.join(" · ")));
        let (title, texts) = self.words(step);
        let theme = if step == THEME { tr(theme::NAMES[theme::chosen()]) } else { "" };
        self.canvas.update_property(&[gtk::accessible::Property::Label(&format!("{title}. {} {theme}", texts.join(" ")))]);
        self.canvas.queue_draw();
    }

    /// Title and paragraphs of each step.
    fn words(&self, step: usize) -> (String, Vec<String>) {
        let (count, folder) = &*self.books.borrow();
        match step {
            THEME => (tr("Choose the paper and the ink").into(), vec![]),
            BOOKS if *count == 0 => (tr("Where are your books?").into(), vec![
                t!("folha keeps a copy in {}. If they already live in another folder, choose it.", folder),
            ]),
            BOOKS => (t!("{} in {}", plural(*count, tr("book"), tr("books")).unwrap_or_default(), folder), vec![
                tr("To add more, drop .epub files on the window, on any screen.").into(),
            ]),
            KEYS => (tr("Try it here").into(), vec![tr("Each screen shows its keys at the bottom. You can click them too.").into()]),
            HELP => (tr("Want help setting it up?").into(), vec![
                t!("{} is on your computer. It opens in the terminal, asks how you read and sets folha up with you.", self.helper.get().unwrap_or_default()),
                tr("You can do this later in the settings, under Help.").into(),
            ]),
            _ => ("folha".into(), vec![
                tr("Your EPUB books on a shelf, with the look of an e-paper screen.").into(),
                tr("A few short steps. Everything can be changed later, in the settings.").into(),
            ]),
        }
    }

    /// Moves until the shelf is where it should be.
    fn run(self: &Rc<Self>) {
        if !self.canvas.settings().is_gtk_enable_animations() {
            self.at.set(self.step.get() as f32);
            self.age.set(f32::MAX);
            self.canvas.queue_draw();
            if self.leaving.get() {
                (self.act)(Act::Done);
            }
            return;
        }
        if self.moving.replace(true) {
            return;
        }
        let (weak, last): (Weak<Self>, _) = (Rc::downgrade(self), Cell::new(None));
        self.canvas.add_tick_callback(move |canvas, clock| {
            let Some(this) = weak.upgrade() else { return glib::ControlFlow::Break };
            let now = clock.frame_time();
            let passed = (now - last.replace(Some(now)).unwrap_or(now)) as f32 / 1000.0;
            this.age.set(this.age.get() + passed);
            let (at, to) = (this.at.get(), this.step.get() as f32);
            let next = to + (at - to) * (-passed / PACE).exp();
            let there = (next - to).abs() < 0.003;
            this.at.set(if there { to } else { next });
            canvas.queue_draw();
            let gone = this.leaving.get() && this.age.get() >= LIFT.0 + LIFT.1 * (this.steps() - 1) as f32;
            if !(gone || there && this.is_still()) {
                return glib::ControlFlow::Continue;
            }
            this.moving.set(false);
            if gone {
                (this.act)(Act::Done);
            }
            glib::ControlFlow::Break
        });
    }

    fn draw(&self, pen: &Pen, width: f32, height: f32) {
        self.spots.borrow_mut().clear();
        let count = self.steps();
        let small = width < 700.0;
        let (spine, gap, margin) = if small { (18.0, 3.0, 14.0) } else { (46.0, 5.0, 44.0) };
        let others = (count - 1) as f32 * (spine + gap);
        let wide = (width - 2.0 * margin - others).min(640.0).round();
        let tall = (height - BOARD as f32 - 24.0).min(430.0).round();
        let foot = ((height + tall - BOARD as f32) / 2.0).round();
        let (at, age, leaving) = (self.at.get(), self.age.get(), self.leaving.get());
        let grown = if leaving { 1.0 } else { 1.0 - (1.0 - (age / 420.0).min(1.0)).powi(3) };
        draw_board(pen, foot, width * grown);
        let mut x = (width - wide - others) / 2.0;
        for i in 0..count {
            let open = openness(at, i);
            let room = spine + (wide - spine) * open;
            let shift = if leaving { lift(age - LIFT.1 * i as f32) } else { drop(age - FALL.0 - FALL.2 * i as f32) };
            let top = foot - tall * (1.0 - SHORT[i] * (1.0 - open)) + shift * foot;
            let place = graphene::Rect::new(x.round(), top.round(), room.round(), (foot + shift * foot).round() - top.round());
            x += room + gap;
            pen.snapshot.push_clip(&place);
            pen.snapshot.save();
            pen.snapshot.translate(&graphene::Point::new(place.x(), place.y()));
            if open < 1.0 {
                // The ones already read have their coats on.
                let coat = COATS[i].filter(|_| i < self.step.get());
                draw_spine(pen, if small { "" } else { tr(NAMES[i]) }, coat, place.width(), place.height());
            }
            if open > 0.0 {
                pen.snapshot.push_opacity(f64::from(open));
                pen.fill(0.0, 0.0, wide, place.height(), &pen.paper);
                self.draw_page(pen, i, wide, tall, (open == 1.0).then_some((place.x(), place.y())));
                pen.snapshot.pop();
            }
            pen.frame_in(0.0, 0.0, place.width(), place.height(), 2.0, if pen.rich { &pen.accent } else { &pen.ink });
            pen.snapshot.restore();
            pen.snapshot.pop();
            if open == 0.0 {
                self.spots.borrow_mut().push((place, Spot::Step(i)));
            }
        }
    }

    /// `corner` is where the page is, once it stands still and can be clicked.
    fn draw_page(&self, pen: &Pen, step: usize, width: f32, height: f32, corner: Option<(f32, f32)>) {
        let small = width < 420.0;
        let (edge, size) = if small { (16.0, 15.0) } else { (EDGE, 17.0) };
        let room = width - 2.0 * edge;
        let spot = |x: f32, y: f32, width: f32, height: f32, spot: Spot| {
            if let Some((left, top)) = corner {
                self.spots.borrow_mut().push((graphene::Rect::new(left + x, top + y, width, height), spot));
            }
        };
        let (title, texts) = self.words(step);
        let mut y = if height < 300.0 { 14.0 } else { 26.0 };
        if step == 0 {
            let side = (height * 0.26).min(110.0);
            draw_leaf(pen, edge - side * 0.18, y, side);
            y += side + 14.0;
        }
        y += write(pen, &title, edge, y, room, if step == 0 { 34.0 } else if small { 20.0 } else { 24.0 }, true) + 14.0;
        match step {
            THEME => {
                let shelf = height - 92.0;
                draw_look(pen, edge, y, room, shelf - 62.0 - y);
                let each = room / (THEMES as f32 + 1.0);
                let (chosen, mut x) = (theme::chosen(), edge);
                for i in 0..THEMES {
                    let open = i == chosen;
                    let wide = if open { each * 2.0 } else { each };
                    let tall = if open { 52.0 } else { 40.0 - [0.0, 6.0, 2.0, 9.0, 4.0][i % 5] };
                    draw_small(pen, i, open, (x.round(), shelf - tall, (wide - 4.0).round(), tall));
                    spot(x, shelf - 56.0, wide, 56.0, Spot::Theme(i));
                    x += wide;
                }
                pen.fill(edge, shelf, room, 6.0, if pen.rich { &pen.accent } else { &pen.ink });
                let name = tr(theme::NAMES[chosen]);
                let after = edge + pen.write(name, edge, shelf + 18.0, 18.0, true, Side::Left, &pen.bright) + 14.0;
                let about = if chosen == 0 { theme::about(0) } else { t!("{} of {}", chosen, THEMES - 1) };
                if small {
                    dim(pen, &about, edge, shelf + 42.0, room);
                } else {
                    dim(pen, &about, after, shelf + 21.0, room - after + edge);
                }
                return;
            }
            BOOKS if self.books.borrow().0 == 0 => {
                let tall = (height * 0.24).min(96.0);
                draw_dashes(pen, edge, y, room, tall);
                let text = pen.layout(if self.loading.get() { tr("downloading…") } else { tr("Drop .epub files here") }, size, true);
                pen.put(&text, edge + (room - text.pixel_size().0 as f32) / 2.0, y + (tall - text.pixel_size().1 as f32) / 2.0, &pen.ink);
                y += tall + 16.0;
            }
            BOOKS => {
                let tall = (height * 0.28).min(110.0);
                draw_books(pen, edge, y, room, tall, self.books.borrow().0);
                y += tall + 22.0;
            }
            KEYS => {
                let page = SAMPLE_PAGES[usize::from(self.second_page.get())];
                let list = tr("t contents · / search · v highlight · w dictionary · f notes · m bookmark · r summary · a settings · ? keys · esc back");
                let inside = room - 32.0;
                let lines = if height < 380.0 { 3 } else { 4 };
                let tall = lines as f32 * 24.0 + 20.0;
                pen.frame_in(edge, y, room, tall, 1.0, if pen.rich { &pen.muted } else { &pen.ink });
                let text = pen.layout(if self.listing.get() { list } else { tr(page) }, size, false);
                text.set_width((inside * pango::SCALE as f32) as i32);
                text.set_wrap(pango::WrapMode::WordChar);
                text.set_line_spacing(1.15);
                text.set_height(-lines);
                text.set_ellipsize(pango::EllipsizeMode::End);
                if self.picked.get() && !self.listing.get() {
                    mark(&text, pen, 0..text.text().len(), 1.0);
                }
                pen.put(&text, edge + 16.0, y + 12.0, &pen.ink);
                y += tall + 12.0;
                let keys = [("→", tr("turns the page"), gdk::Key::Right), ("v", tr("picks a passage"), gdk::Key::v), ("?", tr("lists the keys"), gdk::Key::question)];
                for ((name, text, key), tried) in keys.into_iter().zip(self.tried.get()) {
                    if tried {
                        pen.fill(edge, y + 4.0, 12.0, 12.0, &pen.accent);
                    } else {
                        pen.frame_in(edge, y + 4.0, 12.0, 12.0, 1.0, if pen.rich { &pen.muted } else { &pen.ink });
                    }
                    let name = pen.layout(&in_vim(name), size, true);
                    pen.put(&name, edge + 24.0, y, &pen.accent_text);
                    pen.write(text, edge + 46.0, y, size, false, Side::Left, &(if tried { pen.secondary(0.65) } else { pen.ink }));
                    spot(edge, y - 2.0, room, 26.0, Spot::Key(key));
                    y += 27.0;
                }
                y += 4.0;
            }
            _ => {}
        }
        for text in texts {
            y += write(pen, &text, edge, y, room, size, false) + 12.0;
        }
        let offer = match step {
            BOOKS if self.books.borrow().0 == 0 && !self.loading.get() => Some(("c", t!("start with a free classic, {}", crate::library::free_book().1), gdk::Key::c)),
            HELP => Some(("a", t!("open {}", self.helper.get().unwrap_or_default()), gdk::Key::a)),
            _ => None,
        };
        if let Some((key, text, name)) = offer {
            let text = pen.layout(&format!("{key}  {text}"), size, true);
            text.set_width(((room - 28.0) * pango::SCALE as f32) as i32);
            text.set_wrap(pango::WrapMode::WordChar);
            let (wide, tall) = (text.pixel_size().0 as f32 + 28.0, text.pixel_size().1 as f32 + 18.0);
            y += 4.0;
            if pen.rich {
                pen.fill(edge, y, wide, tall, &pen.surface);
            }
            pen.frame_in(edge, y, wide, tall, 2.0, &pen.accent);
            pen.put(&text, edge + 14.0, y + 10.0, &pen.bright);
            spot(edge, y, wide, tall, Spot::Key(name));
        }
    }
}

const SAMPLE_PAGES: [&str; 2] = [
    "I went to the woods because I wished to live deliberately, to front only the essential facts of life.",
    "Time is but the stream I go a-fishing in. I drink at it; but while I drink I see the sandy bottom.",
];

/// Writes a paragraph and says how tall it is.
fn write(pen: &Pen, text: &str, x: f32, y: f32, width: f32, size: f32, bold: bool) -> f32 {
    let layout = pen.layout(text, size, bold);
    layout.set_width((width.max(1.0) * pango::SCALE as f32) as i32);
    layout.set_wrap(pango::WrapMode::WordChar);
    pen.put(&layout, x, y, &pen.ink);
    layout.pixel_size().1 as f32
}

fn dim(pen: &Pen, text: &str, x: f32, y: f32, width: f32) {
    let layout = pen.layout(text, 15.0, false);
    layout.set_width((width.max(1.0) * pango::SCALE as f32) as i32);
    layout.set_ellipsize(pango::EllipsizeMode::End);
    pen.put(&layout, x, y, &pen.secondary(0.65));
}

/// Paints part of a text: whole ink turns the letters into paper.
fn mark(layout: &pango::Layout, pen: &Pen, part: std::ops::Range<usize>, strength: f32) {
    let sixteen = |color: f32| (color * 65535.0) as u16;
    let bg = if strength == 1.0 { pen.accent } else { pen.highlight };
    let fg = pen.on_accent;
    let list = pango::AttrList::new();
    let add = |mut attribute: pango::Attribute| {
        attribute.set_start_index(part.start as u32);
        attribute.set_end_index(part.end as u32);
        list.insert(attribute);
    };
    add(pango::AttrColor::new_background(sixteen(bg.red()), sixteen(bg.green()), sixteen(bg.blue())).upcast());
    add(pango::AttrInt::new_background_alpha(sixteen(strength).max(1)).upcast());
    if strength == 1.0 {
        add(pango::AttrColor::new_foreground(sixteen(fg.red()), sixteen(fg.green()), sixteen(fg.blue())).upcast());
    }
    layout.set_attributes(Some(&list));
}

/// The app in small: a shelf, and a page with its ruler and a highlight.
fn draw_look(pen: &Pen, x: f32, y: f32, width: f32, height: f32) {
    if height < 50.0 {
        return;
    }
    pen.snapshot.push_clip(&graphene::Rect::new(x, y, width, height));
    let inside = x + 16.0;
    let mut top = y + 12.0;
    if height > 150.0 {
        let tall = (height * 0.4).min(84.0);
        let foot = top + tall;
        let mut left = inside;
        for i in 0..9 {
            let (wide, high) = if i == 0 { (tall * 0.7, tall) } else { (18.0 + (i * 7 % 11) as f32, tall * (0.7 + (i * 13 % 26) as f32 / 100.0)) };
            if left + wide > x + width - 16.0 {
                break;
            }
            let color = pen.series_color(i);
            let cloth = if pen.rich && i > 0 { pen::mix(pen.surface, color, 0.16) } else { pen.paper };
            let coat_fg = if pen.rich { pen::mix(cloth, color, 0.52) } else { pen.ink };
            pen.fill(left, foot - high, wide, high, &cloth);
            COATS[i % COATS.len()].filter(|_| i > 0).inspect(|coat| pen.pattern_in(*coat, left, foot - high, wide, high, coat_fg, cloth));
            if i == 0 {
                draw_leaf(pen, left + wide * 0.1, foot - tall * 0.78, wide * 0.8);
            }
            pen.frame_in(left, foot - high, wide, high, 2.0, if pen.rich { &color } else { &pen.ink });
            left += wide + 4.0;
        }
        pen.fill(x, foot, width, 6.0, if pen.rich { &pen.accent } else { &pen.ink });
        top = foot + 14.0;
    }
    pen.snapshot.save();
    pen.snapshot.translate(&graphene::Point::new(0.0, top));
    let chapter = |i: usize| Block { name: String::new(), start: CHAPTERS[i], end: CHAPTERS[i + 1] };
    ruler::draw(pen, inside, width - 32.0, 10.0, &(0..CHAPTERS.len() - 1).map(chapter).collect::<Vec<_>>(), 38.0, false);
    pen.snapshot.restore();
    top += 28.0;
    let sample = tr(SAMPLE_TEXT);
    let text = pen.layout(sample, 14.0, false);
    text.set_width(((width - 32.0) * pango::SCALE as f32) as i32);
    text.set_wrap(pango::WrapMode::WordChar);
    let line = pen.layout("a", 14.0, false).pixel_size().1 as f32;
    text.set_height(-(((y + height - 8.0 - top) / line) as i32).max(1));
    text.set_ellipsize(pango::EllipsizeMode::End);
    mark(&text, pen, 0..sample.find('.').map_or(0, |end| end + 1), 0.26);
    pen.put(&text, inside, top, &pen.ink);
    pen.snapshot.pop();
    pen.frame_in(x, y, width, height, 2.0, if pen.rich { &pen.muted } else { &pen.ink });
}

const CHAPTERS: [f64; 7] = [0.0, 12.0, 30.0, 47.0, 61.0, 82.0, 100.0];

/// The app's icon in the theme's accent: a leaf that is also a page.
fn draw_leaf(pen: &Pen, x: f32, y: f32, side: f32) {
    let path = |text: &str| gsk::Path::parse(text).expect("a path");
    pen.snapshot.save();
    pen.snapshot.translate(&graphene::Point::new(x, y));
    pen.snapshot.scale(side / 104.0, side / 104.0);
    pen.snapshot.translate(&graphene::Point::new(-12.0, -14.0));
    pen.snapshot.append_fill(&path("M64 16C22 48 26 86 64 102Z"), gsk::FillRule::Winding, &pen.accent);
    pen.snapshot.append_stroke(&path("M64 16C106 48 102 86 64 102C26 86 22 48 64 16ZM64 19V116"), &gsk::Stroke::new(6.0), &pen.accent);
    pen.snapshot.append_stroke(&path("M64 36h19M64 48h26M64 60h29M64 72h28M64 84h23"), &gsk::Stroke::new(5.0), &pen.accent);
    pen.snapshot.restore();
}

fn draw_dashes(pen: &Pen, x: f32, y: f32, width: f32, height: f32) {
    pen.pattern_in(Pattern::Hatch, x, y, width, height, if pen.rich { pen.accent } else { pen.ink }, pen.paper);
    pen.fill(x + 6.0, y + 6.0, width - 12.0, height - 12.0, &pen.paper);
}

/// How far over its place a book is, in shelves, some time after it starts to fall. It bounces once.
fn drop(age: f32) -> f32 {
    let part = age / FALL.1;
    match part {
        ..=0.0 => -1.2,
        ..=0.72 => -1.2 * (1.0 - (part / 0.72).powi(2)),
        ..=1.0 => {
            let bounce = (part - 0.72) / 0.28;
            -0.06 * bounce * (1.0 - bounce)
        }
        _ => 0.0,
    }
}

/// The same for one that leaves.
fn lift(age: f32) -> f32 {
    -1.2 * (age / LIFT.0).clamp(0.0, 1.0).powi(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn books_fall_from_out_of_sight_and_land() {
        assert_eq!([drop(-50.0), drop(0.0)], [-1.2, -1.2]);
        assert!((0..=50).all(|i| drop(i as f32 * 10.0) <= 0.0));
        assert!([FALL.1 * 0.72, FALL.1, f32::MAX].iter().all(|age| drop(*age).abs() < 0.001));
        assert_eq!([lift(0.0).abs(), lift(f32::MAX)], [0.0, -1.2]);
    }
}
