//! A book's card in the library: its cover, the book to scale, and what was done with it.

use std::{cell::{Cell, RefCell}, path::PathBuf, rc::Rc};

use gtk4::{self as gtk, gdk, prelude::*};

use crate::{library::Entry, panel::label, pen::Canvas, ruler::{self, Block}, theme::Theme, shelf::{ABOVE, SHADOW, cover_width, draw_face, draw_ribbon, load_cover}};

const WIDTH: i32 = 340;
const COVER: i32 = 420;
/// In a window smaller than this the list needs all the room for the titles.
const LEAST: (i32, i32) = (1350, 760);

pub struct Card {
    pub widget: gtk::Box,
    face: Canvas,
    cover: RefCell<Option<gdk::Texture>>,
    title: gtk::Label,
    author: gtk::Label,
    done: gtk::Label,
    ruler: Canvas,
    book: RefCell<Option<Entry>>,
    loading: Cell<bool>,
}

impl Card {
    pub fn new() -> Rc<Self> {
        let widget = gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes(["card"]).visible(false).build();
        let face = Canvas::new(WIDTH, COVER + ABOVE as i32);
        let title = label("", "name");
        title.set_wrap(true);
        title.set_lines(2);
        // The cover says how wide the card is, not the title.
        title.set_max_width_chars(1);
        let (author, done) = (label("", "dim"), label("", "done"));
        author.set_max_width_chars(1);
        done.set_max_width_chars(1);
        let ruler = Canvas::new(WIDTH, ruler::MARK as i32 + 22);
        for part in [face.upcast_ref::<gtk::Widget>(), title.upcast_ref(), author.upcast_ref(), done.upcast_ref(), ruler.upcast_ref()] {
            widget.append(part);
        }
        let card = Rc::new(Card {
            widget, face, title, author, done, ruler,
            cover: RefCell::default(), book: RefCell::default(), loading: Cell::new(false),
        });
        let weak = Rc::downgrade(&card);
        card.face.set_draw(move |pen, _, height| {
            let Some(card) = weak.upgrade() else { return };
            let (book, cover) = (card.book.borrow(), card.cover.borrow());
            // The last cover is gone and this one is on its way: a blank moment, not another book's face.
            let Some(book) = book.as_ref().filter(|_| !card.loading.get()) else { return };
            // Drawn at its own size, or the dots would blur. Shorter ones stand on the same line.
            let tall = cover.as_ref().map_or(height - ABOVE, |cover| cover.height() as f32);
            let wide = cover_width(cover.as_ref(), tall);
            pen.snapshot.save();
            pen.snapshot.translate(&gtk::graphene::Point::new(0.0, (height - ABOVE - tall).round()));
            draw_face(pen, cover.as_ref(), &book.title, &book.author, wide, tall + ABOVE);
            pen.frame_in(0.0, ABOVE, wide, tall, 2.0, if pen.rich { &pen.muted } else { &pen.ink });
            if book.percent.is_some() {
                draw_ribbon(pen, wide - 46.0, 0.0, 20.0, 62.0);
            }
            pen.snapshot.restore();
        });
        card
    }

    pub fn fit(self: &Rc<Self>, width: i32, height: i32) {
        self.widget.set_visible(width >= LEAST.0 && height >= LEAST.1);
        self.load();
    }

    pub fn show(self: &Rc<Self>, entry: &Entry, blocks: Rc<Vec<Block>>, done: &str) {
        self.title.set_text(&entry.title);
        self.author.set_text(entry.error.as_ref().unwrap_or(&entry.author));
        self.done.set_text(done);
        let percent = entry.percent.unwrap_or(0.0);
        self.ruler.set_visible(entry.error.is_none());
        self.ruler.set_draw(move |pen, width, _| ruler::draw(pen, 0.0, width, 22.0, &blocks, percent, false));
        self.book.replace(Some(entry.clone()));
        self.cover.take();
        self.load();
        self.face.queue_draw();
    }

    /// One at a time: running down the list opens only some of the covers on the way.
    fn load(self: &Rc<Self>) {
        if !self.widget.is_visible() || self.cover.borrow().is_some() || self.loading.get() {
            return;
        }
        let Some(path) = self.book.borrow().as_ref().map(|book| book.path.clone()) else { return };
        self.loading.set(true);
        let weak = Rc::downgrade(self);
        let from = path.clone();
        load_cover(&from, Theme::load(), WIDTH - SHADOW as i32, COVER, move |cover| {
            let Some(card) = weak.upgrade() else { return };
            card.loading.set(false);
            if card.wants(&path) {
                card.cover.replace(cover);
            } else {
                card.load();
            }
            card.face.queue_draw();
        });
    }

    fn wants(&self, path: &PathBuf) -> bool {
        self.book.borrow().as_ref().is_some_and(|book| book.path == *path)
    }
}
