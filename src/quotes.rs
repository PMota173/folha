//! The highlights as an annotated book: each passage in full with its note in the margin,
//! under a drawing of the book that shows where they are.

use std::{cell::{Cell, RefCell}, rc::Rc};

use gtk4::{self as gtk, glib, prelude::*};

use crate::{
    lang::tr,
    panel::{Panel, Row, foot, hint, label},
    pen::Canvas,
    poster::plural,
    report,
    ruler::{self, Block},
    state::Highlight,
};

const BLOCKS: f32 = 12.0;
/// In a window narrower than this the notes go under the passages.
const NARROW: i32 = 1150;
/// Longer lines are tiring to read.
const MEASURE: i32 = 76;
const MARGIN: i32 = 400;

/// A book with something highlighted.
pub struct Book {
    pub title: String,
    pub blocks: Rc<Vec<Block>>,
    /// How much was read.
    pub percent: f64,
    pub highlights: Vec<Highlight>,
}

#[derive(Default)]
pub struct Quotes {
    books: RefCell<Vec<Book>>,
    rulers: RefCell<Vec<Canvas>>,
    /// Each passage and its margin, one beside the other or one over the other.
    pairs: RefCell<Vec<gtk::Box>>,
    /// What can be done with each passage, in sight only on the chosen one.
    keys: RefCell<Vec<gtk::Label>>,
    narrow: Cell<bool>,
    chosen: Cell<usize>,
}

impl Quotes {
    pub fn new(panel: &Panel) -> Rc<Self> {
        let quotes = Rc::new(Quotes::default());
        let weak = Rc::downgrade(&quotes);
        panel.set_heads(move |row| weak.upgrade()?.head(row));
        let weak = Rc::downgrade(&quotes);
        panel.connect_focused(move |row| {
            let Some(quotes) = weak.upgrade() else { return };
            quotes.chosen.set(row);
            quotes.keys.borrow().iter().enumerate().for_each(|(i, keys)| keys.set_visible(i == row));
            quotes.rulers.borrow().iter().for_each(|ruler| ruler.queue_draw());
        });
        // Unseen: it only hears of the window's width.
        let room = Canvas::new(-1, 0);
        panel.widget.insert_child_after(&room, panel.widget.first_child().as_ref());
        let weak = Rc::downgrade(&quotes);
        room.connect_resized(move |width, _| {
            let Some(quotes) = weak.upgrade() else { return };
            if quotes.narrow.replace(width < NARROW) != (width < NARROW) {
                // Sizes can't change in the middle of handing them out.
                glib::idle_add_local_once(move || quotes.pairs.borrow().iter().for_each(|pair| quotes.arrange(pair)));
            }
        });
        quotes
    }

    pub fn rows(&self, books: Vec<Book>) -> Vec<Row> {
        self.rulers.take();
        self.pairs.take();
        self.keys.take();
        let rows = books.iter().enumerate().flat_map(|(i, book)| {
            // Two books may have the same title.
            book.highlights.iter().map(move |highlight| Row { body: Some(self.passage(highlight)), section: i.to_string(), ..Row::default() })
        }).collect();
        self.books.replace(books);
        rows
    }

    /// The last passage that had the focus.
    pub fn chosen(&self) -> usize {
        self.chosen.get()
    }

    fn passage(&self, highlight: &Highlight) -> gtk::Widget {
        let paragraph = |text: &str, class: &str| {
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            let paragraph = label(&text, class);
            paragraph.set_wrap(true);
            paragraph.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            paragraph.set_yalign(0.0);
            paragraph
        };
        let line = gtk::Box::builder().spacing(20).build();
        let percent = gtk::Label::builder().label(format!("{:.0}%", highlight.percent)).width_chars(4).xalign(1.0).yalign(0.0).css_classes(["dim"]).build();
        line.append(&percent);

        let text = paragraph(&highlight.text, "words");
        text.set_max_width_chars(MEASURE);
        text.set_halign(gtk::Align::Start);
        text.set_lines(10);
        let about = [highlight.section.clone(), report::day(highlight.at), if highlight.sent { tr("in your notes").into() } else { String::new() }];
        let about = about.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ");
        let left = gtk::Box::builder().orientation(gtk::Orientation::Vertical).hexpand(true).build();
        left.append(&text);
        left.append(&label(&about, "source"));
        let keys = foot("keys");
        keys.set_markup(&hint(tr("enter opens · n note · y copies · o sends to notes · x deletes")));
        keys.set_visible(false);
        left.append(&keys);
        self.keys.borrow_mut().push(keys);

        let pair = gtk::Box::builder().spacing(32).hexpand(true).build();
        pair.append(&left);
        let note = paragraph(&highlight.note, "margin");
        note.set_ellipsize(gtk::pango::EllipsizeMode::None);
        note.set_valign(gtk::Align::Start);
        note.set_visible(!highlight.note.is_empty());
        pair.append(&note);
        self.arrange(&pair);
        self.pairs.borrow_mut().push(pair.clone());
        line.append(&pair);
        line.upcast()
    }

    fn arrange(&self, pair: &gtk::Box) {
        let narrow = self.narrow.get();
        pair.set_orientation(if narrow { gtk::Orientation::Vertical } else { gtk::Orientation::Horizontal });
        pair.set_spacing(if narrow { 10 } else { 32 });
        if let Some(note) = pair.last_child().and_downcast::<gtk::Label>() {
            note.set_width_request(if narrow { -1 } else { MARGIN });
            // Without this a long note would take the passage's room.
            note.set_max_width_chars(if narrow { MEASURE } else { 1 });
            note.set_halign(if narrow { gtk::Align::Start } else { gtk::Align::Fill });
        }
    }

    /// The book over its first passage: name, and where in it each one is.
    fn head(self: &Rc<Self>, row: usize) -> Option<gtk::Widget> {
        let books = self.books.borrow();
        let mut first = 0;
        let i = books.iter().position(|book| {
            let here = first == row;
            first += if here { 0 } else { book.highlights.len() };
            here
        })?;
        let head = gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes(["book"]).build();
        let line = gtk::Box::builder().spacing(24).build();
        let title = label(&books[i].title, "side");
        title.set_hexpand(true);
        line.append(&title);
        line.append(&label(&plural(books[i].highlights.len(), tr("passage"), tr("passages")).unwrap_or_default(), "dim"));
        head.append(&line);

        let canvas = Canvas::new(-1, (ruler::MARK + BLOCKS) as i32 + 14);
        let weak = Rc::downgrade(self);
        canvas.set_draw(move |pen, width, _| {
            let Some(quotes) = weak.upgrade() else { return };
            let books = quotes.books.borrow();
            let Some(book) = books.get(i) else { return };
            // Room for half an arrow at each end.
            let (from, width) = (6.0, width - 12.0);
            ruler::draw(pen, from, width, BLOCKS, &book.blocks, book.percent, false);
            let y = ruler::MARK + BLOCKS + 4.0;
            for (j, highlight) in book.highlights.iter().enumerate() {
                let x = from + width * (highlight.percent as f32 / 100.0).clamp(0.0, 1.0);
                if quotes.chosen.get() == first + j {
                    pen.shape(&[(x - 6.0, y + 9.0), (x + 6.0, y + 9.0), (x, y)], &pen.accent);
                } else {
                    pen.fill((x - 1.0).round(), y, 2.0, 7.0, &pen.highlight);
                }
            }
        });
        self.rulers.borrow_mut().push(canvas.clone());
        head.append(&canvas);
        Some(head.upcast())
    }
}
