use std::cell::RefCell;

use gtk4::{self as gtk, glib, prelude::*};

use crate::{lang::tr, panel::{header, label, named, named_hint}, pen::Canvas, state::{Highlight, Summary}};

/// Quotes shown over the fields of a narrow window; more would push them off the screen.
const QUOTES: usize = 3;
/// Less than this and the quotes go over the fields, not beside them.
const NARROW: i32 = 1050;

/// Three sentences about a chapter, with what was highlighted in it to remember by.
pub struct Form {
    pub widget: gtk::Box,
    chapter: gtk::Label,
    quotes: gtk::Box,
    fields: [gtk::TextView; 3],
    /// The texts as they were when it opened.
    before: RefCell<[String; 3]>,
}

impl Form {
    pub fn new() -> Self {
        let widget = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .css_classes(["screen", "panel"])
            .visible(false)
            .build();
        let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let chapter = label("", "section");
        body.append(&chapter);
        let both = gtk::Box::builder().spacing(12).vexpand(true).build();
        let writing = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let side = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let quotes = gtk::Box::new(gtk::Orientation::Vertical, 0);
        side.append(&named("Highlights", "field"));
        side.append(&quotes);
        both.append(&writing);
        both.append(&side);
        body.append(&both);
        let fields = ["Idea", "Trade-off", "Where I've seen it"].map(|name| {
            let field = gtk::TextView::builder()
                .wrap_mode(gtk::WrapMode::WordChar)
                .accepts_tab(false)
                .height_request(64)
                .vexpand(true)
                .build();
            writing.append(&named(name, "field"));
            writing.append(&field);
            field
        });
        let scroll = gtk::ScrolledWindow::builder().child(&body).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build();
        // Unseen: it only hears of the window's width.
        let room = Canvas::new(-1, 0);
        let (pair, texts, kept) = (both.downgrade(), writing.downgrade(), quotes.downgrade());
        room.connect_resized(move |width, _| {
            let (pair, texts, kept) = (pair.clone(), texts.clone(), kept.clone());
            // Sizes can't change in the middle of handing them out.
            glib::idle_add_local_once(move || {
                let (Some(pair), Some(texts), Some(kept)) = (pair.upgrade(), texts.upgrade(), kept.upgrade()) else { return };
                let wide = width >= NARROW;
                pair.set_orientation(if wide { gtk::Orientation::Horizontal } else { gtk::Orientation::Vertical });
                pair.set_homogeneous(wide);
                pair.set_spacing(if wide { 48 } else { 12 });
                // Over the fields, to be read before writing.
                let side = kept.parent();
                pair.reorder_child_after(&texts, side.as_ref().filter(|_| !wide));
                side.inspect(|side| side.set_visible(wide || kept.first_child().is_some_and(|first| first.has_css_class("recall"))));
                fold(&kept, wide);
            });
        });
        widget.append(&header("Summary").0);
        widget.append(&room);
        widget.append(&scroll);
        widget.append(&named_hint("enter goes to the next one and saves on the last · esc skips"));
        Form { widget, chapter, quotes, fields, before: RefCell::default() }
    }

    pub fn is_open(&self) -> bool {
        self.widget.is_visible()
    }

    pub fn show(&self, chapter: &str, summary: &Summary, highlights: &[Highlight]) {
        self.chapter.set_text(chapter);
        while let Some(old) = self.quotes.first_child() {
            self.quotes.remove(&old);
        }
        for highlight in highlights {
            let text = |text: &str| glib::markup_escape_text(&text.split_whitespace().collect::<Vec<_>>().join(" "));
            let note = if highlight.note.is_empty() { String::new() } else { format!("\n<i>{}</i>", text(&highlight.note)) };
            let quote = gtk::Label::builder().xalign(0.0).wrap(true).css_classes(["recall"]).build();
            quote.set_markup(&format!("“{}”{note}", text(&highlight.text)));
            self.quotes.append(&quote);
        }
        if highlights.is_empty() {
            let nothing = label(tr("None in this chapter."), "dim");
            nothing.set_margin_start(12);
            self.quotes.append(&nothing);
        }
        let wide = self.widget.root().is_none_or(|root| root.width() >= NARROW);
        self.quotes.parent().inspect(|side| side.set_visible(wide || !highlights.is_empty()));
        fold(&self.quotes, wide);
        for (field, text) in self.fields.iter().zip([&summary.idea, &summary.tradeoff, &summary.seen]) {
            field.buffer().set_text(text);
        }
        self.before.replace(self.texts());
        self.widget.set_visible(true);
        self.fields[0].grab_focus();
    }

    /// Goes to the next field; false on the last one.
    pub fn next(&self) -> bool {
        let here = self.fields.iter().position(|field| field.has_focus()).unwrap_or(0);
        self.fields.get(here + 1).is_some_and(|field| field.grab_focus())
    }

    /// What was written since it opened.
    pub fn unsaved(&self) -> Option<String> {
        let texts = self.texts();
        (texts != *self.before.borrow()).then(|| texts.join(" "))
    }

    /// Idea, trade-off and where it was seen.
    pub fn texts(&self) -> [String; 3] {
        self.fields.each_ref().map(|field| {
            let buffer = field.buffer();
            buffer.text(&buffer.start_iter(), &buffer.end_iter(), false).trim().to_owned()
        })
    }
}

/// Hides the quotes there is no room for.
fn fold(quotes: &gtk::Box, wide: bool) {
    let rows = std::iter::successors(quotes.first_child(), |row| row.next_sibling());
    rows.enumerate().for_each(|(i, row)| row.set_visible(wide || i < QUOTES));
}
