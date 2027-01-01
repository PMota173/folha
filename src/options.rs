//! The settings: a group at a time, each row with what it does, and what it changes drawn beside it.

use std::{cell::{Cell, RefCell}, rc::Rc};

use gtk4::{self as gtk, gdk, glib, graphene, pango, prelude::*};

use crate::{
    app::SAMPLE_TEXT,
    lang::tr,
    panel::{clickable, foot, header, hint, label, press},
    pen::{Canvas, Pen, Side},
    poster::plural,
    ruler::{self, Block},
    settings::{self, Bar, GROUPS, Settings},
    themes,
};

/// In a window narrower than this there is no drawing, and under the other the groups go over the rows.
const NARROW: i32 = 1000;
const NARROWER: i32 = 700;

pub enum Control {
    Themes,
    Options(Vec<&'static str>, usize),
    /// Many options in an order, as squares.
    Steps(Vec<&'static str>, usize),
    /// Somewhere else, with what is there now.
    Opens(String),
}

pub struct Line {
    /// Its number in `settings`.
    pub id: usize,
    pub name: &'static str,
    pub control: Control,
}

/// What the drawings show.
#[derive(Default)]
pub struct Facts {
    pub settings: Option<Settings>,
    /// The page the reader is on, if a book is open.
    pub page: Option<String>,
    pub books: usize,
    pub folder: String,
    pub questions: Vec<String>,
}

pub struct Options {
    pub widget: gtk::Box,
    groups: gtk::Box,
    /// The same groups in one line, for a narrow window.
    strip: gtk::Label,
    list: gtk::ListBox,
    rows: gtk::ScrolledWindow,
    view: Canvas,
    foot: gtk::Label,
    /// Each row in sight and what it says when chosen.
    shown: RefCell<Vec<(usize, gtk::Label)>>,
    /// Every row there is, in order.
    all: RefCell<Vec<usize>>,
    chosen: Cell<usize>,
    facts: RefCell<Facts>,
}

impl Options {
    pub fn new() -> Rc<Self> {
        let widget = gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes(["screen", "panel"]).visible(false).build();
        let (header, ..) = header("Settings");
        let strip = foot("strip");
        let groups = gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes(["groups"]).width_request(210).build();
        let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).build();
        let rows = gtk::ScrolledWindow::builder().child(&list).hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).hexpand(true).build();
        let view = Canvas::new(-1, -1);
        let body = gtk::Box::builder().spacing(28).build();
        body.append(&groups);
        body.append(&rows);
        body.append(&view);
        let foot = foot("status");
        // Unseen: it only hears of the window's width.
        let room = Canvas::new(-1, 0);
        for part in [header.upcast_ref::<gtk::Widget>(), room.upcast_ref(), strip.upcast_ref(), body.upcast_ref(), foot.upcast_ref()] {
            widget.append(part);
        }
        let this = Rc::new(Options {
            widget, groups, strip, list, rows, view, foot,
            shown: RefCell::default(),
            all: RefCell::default(),
            chosen: Cell::default(),
            facts: RefCell::default(),
        });
        let weak = Rc::downgrade(&this);
        room.connect_resized(move |width, _| {
            let weak = weak.clone();
            // Sizes can't change in the middle of handing them out.
            glib::idle_add_local_once(move || {
                weak.upgrade().inspect(|this| this.fit(width));
            });
        });
        let weak = Rc::downgrade(&this);
        this.view.set_draw(move |pen, width, height| {
            weak.upgrade().inspect(|this| this.draw(pen, width, height));
        });
        this
    }

    fn fit(&self, width: i32) {
        self.groups.set_visible(width >= NARROWER);
        self.strip.set_visible(width < NARROWER);
        self.view.set_visible(width >= NARROW);
        self.view.set_size_request((width * 2 / 5).min(620), -1);
    }

    pub fn is_open(&self) -> bool {
        self.widget.is_visible()
    }

    pub fn chosen(&self) -> usize {
        self.chosen.get()
    }

    /// A click on a row that isn't on one of its options.
    pub fn connect_opened(self: &Rc<Self>, opened: impl Fn(usize) + 'static) {
        let weak = Rc::downgrade(self);
        self.list.connect_row_activated(move |_, row| {
            let Some(this) = weak.upgrade() else { return };
            let id = this.shown.borrow().get(row.index() as usize).map(|(id, _)| *id);
            id.inspect(|id| {
                this.take(*id);
                opened(*id);
            });
        });
    }

    pub fn show(self: &Rc<Self>, lines: Vec<Line>, facts: Facts, chosen: usize) {
        self.facts.replace(facts);
        let there = |id: &usize| lines.iter().any(|line| line.id == *id);
        let chosen = if there(&chosen) { chosen } else { 0 };
        self.all.replace(GROUPS.iter().flat_map(|(_, ids)| ids.iter().copied()).filter(there).collect());
        let group = group_of(chosen);
        self.show_groups(group);

        self.list.remove_all();
        self.shown.take();
        let mut lines: Vec<_> = lines.into_iter().filter(|line| group_of(line.id) == group).collect();
        lines.sort_by_key(|line| GROUPS[group].1.iter().position(|id| *id == line.id));
        for line in lines {
            let body = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).build();
            body.append(&label(line.name, "title"));
            body.append(&control(line.id, line.control));
            let about = label(tr(settings::about(line.id)), "about-it");
            about.set_ellipsize(pango::EllipsizeMode::None);
            about.set_wrap(true);
            about.set_visible(false);
            body.append(&about);
            self.list.append(&body);
            let Some(row) = body.parent() else { continue };
            row.update_property(&[gtk::accessible::Property::Label(line.name), gtk::accessible::Property::Description(tr(settings::about(line.id)))]);
            let (weak, id) = (Rc::downgrade(self), line.id);
            row.connect_has_focus_notify(move |row| {
                // Only that: if the rows moved between press and release, the click would miss.
                weak.upgrade().filter(|_| row.has_focus()).inspect(|this| this.chosen.set(id));
            });
            self.shown.borrow_mut().push((line.id, about));
        }
        self.widget.set_visible(true);
        self.focus(chosen);
    }

    fn show_groups(&self, group: usize) {
        while let Some(old) = self.groups.first_child() {
            self.groups.remove(&old);
        }
        let mut strip = vec![];
        for (i, (name, _)) in GROUPS.iter().enumerate() {
            let name = tr(name);
            strip.push(if i == group { format!("<b>[{}]</b>", solid(name)) } else { format!("<a href='group {i}'>{}</a>", solid(name)) });
            let line = label(&if i == group { format!("[{name}]") } else { format!(" {name} ") }, if i == group { "title" } else { "press" });
            line.set_halign(gtk::Align::Start);
            if i != group {
                let click = gtk::GestureClick::new();
                click.connect_released(move |click, _, _, _| {
                    click.widget().inspect(|line| press(line, &[&format!("group {i}")]));
                });
                line.add_controller(click);
                line.set_cursor_from_name(Some("pointer"));
            }
            self.groups.append(&line);
        }
        self.strip.set_markup(&strip.join(" · "));
    }

    /// The chosen row says what it is for.
    fn take(&self, id: usize) {
        self.chosen.set(id);
        self.shown.borrow().iter().for_each(|(other, about)| about.set_visible(*other == id));
        let does = if settings::opens(id) { tr("enter opens") } else { tr("← → change") };
        let does = if id == 0 { format!("{} · {}", tr("← → change"), tr("enter opens")) } else { does.into() };
        self.foot.set_markup(&hint(&format!("{} · {does} · {} · {}", tr("↑ ↓ choose"), tr("tab next group"), tr("esc closes"))));
        self.view.queue_draw();
    }

    fn focus(&self, id: usize) {
        let place = self.shown.borrow().iter().position(|(other, _)| *other == id);
        let Some(row) = place.and_then(|place| self.list.row_at_index(place as i32)) else { return };
        row.grab_focus();
        self.take(id);
        // Rows only have their new sizes after a frame.
        let (rows, frames) = (self.rows.clone(), Cell::new(0));
        row.add_tick_callback(move |row, _| {
            if frames.replace(frames.get() + 1) == 0 {
                return glib::ControlFlow::Continue;
            }
            if let Some(place) = row.compute_bounds(&rows).filter(|_| row.has_focus()) {
                let scroll = rows.vadjustment();
                let under = f64::from(place.y() + place.height()) - scroll.page_size();
                scroll.set_value(scroll.value() + if place.y() < 0.0 { f64::from(place.y()) } else { under.max(0.0) });
            }
            glib::ControlFlow::Break
        });
    }

    /// The row after or before the chosen one. Says it if it is in another group, for the app to show.
    pub fn step(&self, step: isize) -> Option<usize> {
        let next = {
            let all = self.all.borrow();
            let now = all.iter().position(|id| *id == self.chosen.get()).unwrap_or(0);
            all[now.saturating_add_signed(step).min(all.len() - 1)]
        };
        if group_of(next) != group_of(self.chosen.get()) {
            return Some(next);
        }
        self.focus(next);
        None
    }

    /// The first row of the group some steps away.
    pub fn next_group(&self, step: usize) -> usize {
        GROUPS[(group_of(self.chosen.get()) + step) % GROUPS.len()].1[0]
    }

    fn draw(&self, pen: &Pen, width: f32, height: f32) {
        let facts = self.facts.borrow();
        let Some(settings) = facts.settings else { return };
        let (width, height) = (width - 10.0, (height - 10.0).min(width * 1.25));
        if width < 100.0 || height < 100.0 {
            return;
        }
        pen.fill(8.0, 8.0, width, height, &pen.subtle(0.35));
        pen.fill(0.0, 0.0, width, height, &pen.paper);
        pen.snapshot.push_clip(&graphene::Rect::new(0.0, 0.0, width, height));
        let edge = 28.0;
        let room = width - 2.0 * edge;
        let write = |text: &str, y: f32, size: f32, bold: bool| write(pen, text, edge, y, room, size, bold);
        let books = |count: usize| {
            let tall = (height * 0.3).min(150.0);
            themes::draw_books(pen, edge, 34.0, room, tall, count);
            tall + 62.0
        };
        match self.chosen.get() {
            settings::VIM_ROW => draw_keys(pen, width, settings.vim()),
            settings::SUMMARY_ROW | settings::QUESTIONS => {
                let mut y = 26.0;
                y += write(tr("Summary"), y, 24.0, true) + 16.0;
                let empty = vec![String::new()];
                for question in if facts.questions.is_empty() { &empty } else { &facts.questions } {
                    if !question.is_empty() {
                        y += write(question, y, 17.0, false) + 6.0;
                    }
                    let tall = if question.is_empty() { 150.0 } else { 58.0 };
                    pen.frame(edge, y, room, tall, 1.0);
                    y += tall + 16.0;
                }
            }
            settings::BOOKS => {
                let y = books(facts.books);
                write(&t!("{} in {}", plural(facts.books, tr("book"), tr("books")).unwrap_or_else(|| tr("no books yet").into()), facts.folder), y, 17.0, true);
            }
            settings::WELCOME => _ = books(5),
            settings::NOTES => {
                let mut y = 26.0;
                let quote = format!("> {}", tr("I went to the woods because I wished to live deliberately, to front only the essential facts of life."));
                for (text, bold) in [("# Walden", true), (&format!("## {}", tr("Highlights")), true), (&quote, false), (&format!("## {}", tr("Summary")), true)] {
                    y += write(text, y, 17.0, bold) + 16.0;
                }
            }
            settings::LANGUAGE_ROW => {
                let names = [tr("Library"), tr("Highlights"), tr("Time"), tr("Save article"), tr("Settings")];
                let mut y = 26.0;
                for name in names {
                    y += write(name, y, 22.0, true) + 16.0;
                }
            }
            settings::TRANSLATION_ROW | settings::DICTIONARIES => {
                let y = 26.0 + write("left", 26.0, 34.0, true) + 10.0;
                write(MEANINGS[settings.chosen(settings::TRANSLATION_ROW)], y, 18.0, false);
            }
            settings::ASSISTANT | settings::AI_LANGUAGE => {
                let mut y = 26.0;
                y += write(tr("I went to the woods because I wished to live deliberately, to front only the essential facts of life."), y, 17.0, true) + 18.0;
                write(tr("To front is to face: he wants to deal only with what matters."), y, 17.0, false);
            }
            settings::SET_UP => {
                write(tr("When do you usually read, and for how long?"), 26.0, 17.0, false);
                write("> _", 90.0, 17.0, true);
            }
            id => draw_page(pen, &settings, facts.page.as_deref(), id == settings::FIGURES_ROW, width, height),
        }
        pen.snapshot.pop();
        pen.frame_in(0.0, 0.0, width, height, 2.0, if pen.rich { &pen.accent } else { &pen.ink });
    }
}

fn group_of(id: usize) -> usize {
    GROUPS.iter().position(|(_, ids)| ids.contains(&id)).unwrap_or(0)
}

/// What there is to choose, that can also be clicked.
fn control(id: usize, control: Control) -> gtk::Widget {
    // A name stays in one line.
    match control {
        Control::Themes => {
            // The name goes under them: beside, a narrow window would cut it.
            let line = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).build();
            line.append(&themes::small_shelf());
            line.append(&label(tr(crate::theme::NAMES[crate::theme::chosen()]), "text"));
            line.upcast()
        }
        Control::Options(names, chosen) => {
            let line = label("", "text");
            line.set_ellipsize(pango::EllipsizeMode::None);
            line.set_wrap(true);
            let names = names.iter().enumerate();
            let names = names.map(|(i, name)| if i == chosen { format!("<b>[{}]</b>", solid(name)) } else { format!("<a href='set {id} {i}'>\u{a0}{}\u{a0}</a>", solid(name)) });
            line.set_markup(&names.collect::<Vec<_>>().join(" "));
            clickable(&line);
            line.upcast()
        }
        Control::Steps(names, chosen) => {
            const SIDE: f32 = 18.0;
            const STEP: f32 = 22.0;
            let squares = Canvas::new((names.len() as f32 * STEP) as i32, SIDE as i32);
            squares.set_valign(gtk::Align::Center);
            let count = names.len();
            squares.set_draw(move |pen, _, _| {
                for i in 0..count {
                    let x = i as f32 * STEP;
                    if i <= chosen {
                        pen.fill(x, 0.0, SIDE, SIDE, &pen.accent);
                    } else {
                        pen.frame_in(x, 0.0, SIDE, SIDE, 2.0, if pen.rich { &pen.muted } else { &pen.ink });
                    }
                }
            });
            let click = gtk::GestureClick::new();
            click.connect_released(move |click, _, x, _| {
                let hit = (x as f32 / STEP).max(0.0) as usize;
                click.widget().inspect(|squares| press(squares, &[&format!("set {id} {}", hit.min(count - 1))]));
            });
            squares.add_controller(click);
            squares.set_cursor_from_name(Some("pointer"));
            let line = gtk::Box::builder().spacing(12).build();
            line.append(&squares);
            line.append(&label(names[chosen], "title"));
            line.upcast()
        }
        Control::Opens(now) => label(&now, "text").upcast(),
    }
}

/// "left" in each language of `translation`, as a dictionary explains it.
const MEANINGS: [&str; 6] = [
    "on the side of the heart; also “went away”",
    "esquerdo; também “saiu, deixou”",
    "izquierdo; también “salió, dejó”",
    "gauche ; aussi « partit, laissa »",
    "links; auch „ging, verließ“",
    "sinistro; anche “partì, lasciò”",
];

/// Writes a paragraph and says how tall it is.
fn write(pen: &Pen, text: &str, x: f32, y: f32, width: f32, size: f32, bold: bool) -> f32 {
    let layout = pen.layout(text, size, bold);
    layout.set_width((width.max(1.0) * pango::SCALE as f32) as i32);
    layout.set_wrap(pango::WrapMode::WordChar);
    pen.put(&layout, x, y, &pen.ink);
    layout.pixel_size().1 as f32
}

/// The arrows as on a keyboard, each with the letter that does the same.
fn draw_keys(pen: &Pen, width: f32, vim: bool) {
    const SIDE: f32 = 64.0;
    const STEP: f32 = 72.0;
    let left = (width - SIDE) / 2.0 - STEP;
    for (arrow, letter, column, row) in [("↑", "k", 1.0, 0.0), ("←", "h", 0.0, 1.0), ("↓", "j", 1.0, 1.0), ("→", "l", 2.0, 1.0)] {
        let (x, y) = (left + column * STEP, 40.0 + row * STEP);
        if pen.rich {
            pen.fill(x, y, SIDE, SIDE, &pen.surface);
        }
        pen.frame_in(x, y, SIDE, SIDE, 2.0, &pen.accent);
        pen.fill(x, y + SIDE - 5.0, SIDE, 5.0, &pen.accent);
        let text = pen.layout(&if vim { format!("{arrow} {letter}") } else { arrow.into() }, 22.0, true);
        let (wide, tall) = text.pixel_size();
        pen.put(&text, x + (SIDE - wide as f32) / 2.0, y + (SIDE - 5.0 - tall as f32) / 2.0, &pen.bright);
    }
    write(pen, tr("← → turn the pages, and ↑ ↓ move in the lists."), 28.0, 220.0, width - 56.0, 17.0, false);
}

/// A page as the settings leave it, with letters of their real size.
fn draw_page(pen: &Pen, settings: &Settings, page: Option<&str>, figure: bool, width: f32, height: f32) {
    let mut foot = height;
    if !settings.hides_footer() {
        foot -= 58.0;
        let chapters = [0.0, 12.0, 30.0, 47.0, 61.0, 82.0, 100.0];
        let blocks: Vec<_> = chapters.windows(2).map(|ends| Block { name: String::new(), start: ends[0], end: ends[1] }).collect();
        pen.snapshot.save();
        pen.snapshot.translate(&graphene::Point::new(0.0, foot));
        ruler::draw(pen, 20.0, width - 40.0, 10.0, &blocks, 38.0, false);
        pen.snapshot.restore();
        let place = pen.write("38%", width - 20.0, foot + 28.0, 14.0, false, Side::Right, &pen.secondary(0.65));
        if settings.bar() == Bar::Always {
            let keys = pen.layout(tr("t contents · / search · v highlight · w dictionary · f notes · m bookmark · r summary · a settings · ? keys · esc back"), 14.0, false);
            keys.set_width(((width - 60.0 - place) * pango::SCALE as f32) as i32);
            keys.set_ellipsize(pango::EllipsizeMode::End);
            pen.put(&keys, 20.0, foot + 28.0, &pen.accent_text);
        }
    }
    if figure {
        foot -= 170.0;
        let colors = [(0.82, 0.30, 0.25), (0.26, 0.52, 0.75), (0.53, 0.60, 0.22), (0.82, 0.64, 0.08)];
        for (i, (red, green, blue)) in colors.into_iter().enumerate() {
            let (tall, strength) = (60.0 + i as f32 * 26.0, 0.9 - i as f32 * 0.2);
            let color = if settings.chosen(settings::FIGURES_ROW) == 1 { gdk::RGBA::new(red, green, blue, 1.0) } else { pen.faint(strength) };
            pen.fill(width / 2.0 - 110.0 + i as f32 * 58.0, foot + 150.0 - tall, 44.0, tall, &color);
        }
        pen.block(width / 2.0 - 124.0, foot + 150.0, 248.0, 2.0);
    }
    let (font, size, measure, leading) = settings.sample();
    // The widest there is almost fills the drawing.
    let wide = (width * 0.92 * measure / (size * 54.0)).round();
    let two = settings.chosen(settings::PAGES_ROW) == 1;
    let gap = 28.0;
    let column = if two { (wide - gap) / 2.0 } else { wide };
    // At the end of a chapter there is too little left to fill the drawing.
    let sample = page.filter(|page| page.len() > 600).map_or_else(|| [tr(SAMPLE_TEXT); 12].join(" "), Into::into);
    let text = pen.layout(&sample, size / pen.scale, false);
    let mut description = text.font_description().unwrap_or_default();
    description.set_family(&font);
    text.set_font_description(Some(&description));
    text.set_width((column.max(1.0) * pango::SCALE as f32) as i32);
    text.set_wrap(pango::WrapMode::WordChar);
    // Pango multiplies the font's own line, and CSS the size of the letters.
    let own = text.line_readonly(0).map_or(size, |line| line.pixel_extents().1.height() as f32);
    text.set_line_spacing(leading * size / own.max(1.0));
    // Whole lines only: where each one starts, and where the next would.
    let mut lines = vec![];
    let mut all = text.iter();
    loop {
        lines.push(all.line_yrange().0 as f32 / pango::SCALE as f32);
        if !all.next_line() {
            break;
        }
    }
    lines.push(text.pixel_size().1 as f32);
    let fit = lines.iter().rposition(|top| *top <= foot - 40.0).unwrap_or(0).max(1);
    let left = (width - wide) / 2.0;
    for i in 0..if two { 2 } else { 1 } {
        let x = left + i as f32 * (column + gap);
        let end = lines.len() - 1;
        let (from, to) = (lines[(i * fit).min(end)], lines[((i + 1) * fit).min(end)]);
        pen.snapshot.push_clip(&graphene::Rect::new(x, 24.0, column + 2.0, to - from));
        pen.put(&text, x, 24.0 - from, &pen.ink);
        pen.snapshot.pop();
    }
}

/// A name for markup, that stays on one line.
fn solid(name: &str) -> String {
    glib::markup_escape_text(&name.replace(' ', "\u{a0}")).into()
}
