use std::cell::RefCell;

use gtk4::{self as gtk, prelude::*};

use crate::{panel::{header, label, named, named_hint}, state::{Highlight, Summary}};

/// Quotes shown next to the summary; more would push the fields off the screen.
const QUOTES: usize = 4;

/// Three sentences about a chapter, with what was highlighted in it to remember by.
pub struct Form {
    pub widget: gtk::Box,
    chapter: gtk::Label,
    quotes: gtk::Label,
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
        let quotes = gtk::Label::builder().xalign(0.0).wrap(true).css_classes(["quotes"]).build();
        body.append(&chapter);
        body.append(&quotes);
        let fields = ["Idea", "Trade-off", "Where I've seen it"].map(|name| {
            let field = gtk::TextView::builder()
                .wrap_mode(gtk::WrapMode::WordChar)
                .accepts_tab(false)
                .height_request(64)
                .build();
            body.append(&named(name, "field"));
            body.append(&field);
            field
        });
        let scroll = gtk::ScrolledWindow::builder().child(&body).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build();
        widget.append(&header("Summary").0);
        widget.append(&scroll);
        widget.append(&named_hint("enter goes to the next one and saves on the last · esc skips"));
        Form { widget, chapter, quotes, fields, before: RefCell::default() }
    }

    pub fn is_open(&self) -> bool {
        self.widget.is_visible()
    }

    pub fn show(&self, chapter: &str, summary: &Summary, highlights: &[Highlight]) {
        self.chapter.set_text(chapter);
        let first = highlights.iter().take(QUOTES);
        let quotes: Vec<_> = first.map(|h| format!("“{}”", h.text.split_whitespace().collect::<Vec<_>>().join(" "))).collect();
        self.quotes.set_text(&quotes.join("\n\n"));
        self.quotes.set_visible(!quotes.is_empty());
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
