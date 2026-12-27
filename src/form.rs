use std::cell::{Cell, RefCell};

use gtk4::{self as gtk, glib, prelude::*};

use crate::{lang::tr, panel::{self, header, label, named}, pen::Canvas, state::Highlight};

/// Quotes shown over the fields of a narrow window; more would push them off the screen.
const QUOTES: usize = 3;
/// Less than this and the quotes go over the fields, not beside them.
const NARROW: i32 = 1050;

/// What is being written.
#[derive(Clone, Copy, PartialEq)]
pub enum Subject {
    Summary,
    /// The questions, not the answers.
    Questions,
    /// The one the AI speaks.
    Language,
}

/// A chapter's summary, with what was highlighted in it to remember by. The reader's own questions and the AI's language are written here too.
pub struct Form {
    pub widget: gtk::Box,
    name: gtk::Label,
    hint: gtk::Label,
    chapter: gtk::Label,
    quotes: gtk::Box,
    writing: gtk::Box,
    /// Each with its question.
    fields: RefCell<Vec<(String, gtk::TextView)>>,
    /// The texts as they were when it opened.
    before: RefCell<Vec<(String, String)>>,
    subject: Cell<Subject>,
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
        chapter.set_wrap(true);
        chapter.set_ellipsize(gtk::pango::EllipsizeMode::None);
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
                side.inspect(|side| side.set_visible(kept.first_child().is_some_and(|first| wide || first.has_css_class("recall"))));
                fold(&kept, wide);
            });
        });
        let (header, name, _) = header("");
        let hint = panel::foot("status");
        widget.append(&header);
        widget.append(&room);
        widget.append(&scroll);
        widget.append(&hint);
        Form { widget, name, hint, chapter, quotes, writing, fields: RefCell::default(), before: RefCell::default(), subject: Cell::new(Subject::Summary) }
    }

    pub fn is_open(&self) -> bool {
        self.widget.is_visible()
    }

    pub fn subject(&self) -> Subject {
        self.subject.get()
    }

    /// Asks each question, with what was answered before.
    pub fn show(&self, chapter: &str, answers: &[(String, String)], highlights: &[Highlight]) {
        self.subject.set(Subject::Summary);
        self.name.set_text(tr("Summary"));
        self.hint.set_markup(&panel::hint(if answers.len() > 1 {
            tr("enter goes to the next one and saves on the last · shift enter new line · esc skips")
        } else {
            tr("enter saves · shift enter new line · esc skips")
        }));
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
        self.fill(answers);
    }

    /// The questions themselves, one in each field.
    pub fn show_questions(&self, questions: &[String]) {
        self.ask(Subject::Questions, tr("Questions"), tr("What you want to ask yourself in each summary. With none, there is one free field."),
            tr("enter adds one more and saves on an empty one · esc closes"));
        let questions = questions.iter().map(String::as_str).chain([""]);
        self.fill(&questions.map(|question| (String::new(), question.to_owned())).collect::<Vec<_>>());
        // Where the next one is written.
        self.fields.borrow().last().inspect(|(_, field)| {
            field.grab_focus();
        });
    }

    /// The language the AI speaks, in the reader's words.
    pub fn show_language(&self, now: &str) {
        self.ask(Subject::Language, tr("AI language"), tr("Any language, in your words. Empty, explanations come in the app's language and translations in the one of “Translate to”."),
            tr("enter saves · esc closes"));
        self.fill(&[(String::new(), now.to_owned())]);
    }

    /// Gets ready for something of the settings, which has no quotes.
    fn ask(&self, subject: Subject, name: &str, about: &str, hint: &str) {
        self.subject.set(subject);
        self.name.set_text(name);
        self.hint.set_markup(&panel::hint(hint));
        self.chapter.set_text(about);
        while let Some(old) = self.quotes.first_child() {
            self.quotes.remove(&old);
        }
        self.quotes.parent().inspect(|side| side.set_visible(false));
    }

    fn fill(&self, texts: &[(String, String)]) {
        while let Some(old) = self.writing.first_child() {
            self.writing.remove(&old);
        }
        self.fields.take();
        texts.iter().for_each(|(question, text)| self.add(question, text));
        self.before.replace(self.texts());
        self.widget.set_visible(true);
        self.fields.borrow().first().inspect(|(_, field)| {
            field.grab_focus();
        });
    }

    fn add(&self, question: &str, text: &str) {
        let subject = self.subject.get();
        let summary = subject == Subject::Summary;
        let field = gtk::TextView::builder()
            .wrap_mode(gtk::WrapMode::WordChar)
            .accepts_tab(false)
            .height_request(if summary { 64 } else { -1 })
            .vexpand(summary)
            .build();
        field.buffer().set_text(text);
        let name = match subject {
            Subject::Summary => question.to_owned(),
            Subject::Questions => (self.fields.borrow().len() + 1).to_string(),
            Subject::Language => tr("Language").to_owned(),
        };
        // The free field stands level with the first quote.
        let name = label(if name.is_empty() { tr("In your words") } else { &name }, "field");
        name.set_wrap(true);
        name.set_ellipsize(gtk::pango::EllipsizeMode::None);
        self.writing.append(&name);
        self.writing.append(&field);
        // A text measures itself before it knows its width, and is left too tall or too short.
        let new = field.downgrade();
        glib::timeout_add_local_once(std::time::Duration::from_millis(50), move || {
            new.upgrade().inspect(|field| field.queue_resize());
        });
        self.fields.borrow_mut().push((question.to_owned(), field));
    }

    /// Goes to the next field; false when there is nothing more to write.
    pub fn next(&self) -> bool {
        let (here, last) = {
            let fields = self.fields.borrow();
            (fields.iter().position(|(_, field)| field.has_focus()).unwrap_or(0), fields.len() - 1)
        };
        if here == last && (self.subject.get() != Subject::Questions || written(&self.fields.borrow()[here].1).is_empty()) {
            return false;
        }
        if here == last {
            self.add("", "");
        }
        self.fields.borrow()[here + 1].1.grab_focus()
    }

    /// What was written since it opened.
    pub fn unsaved(&self) -> Option<String> {
        let texts = self.texts();
        (texts != *self.before.borrow()).then(|| texts.into_iter().map(|(_, text)| text).collect::<Vec<_>>().join(" "))
    }

    /// What was written, with its question, leaving out the empty fields.
    pub fn texts(&self) -> Vec<(String, String)> {
        let texts = self.fields.borrow().iter().map(|(question, field)| (question.clone(), written(field))).collect::<Vec<_>>();
        texts.into_iter().filter(|(_, text)| !text.is_empty()).collect()
    }
}

fn written(field: &gtk::TextView) -> String {
    let buffer = field.buffer();
    buffer.text(&buffer.start_iter(), &buffer.end_iter(), false).trim().to_owned()
}

/// Hides the quotes there is no room for.
fn fold(quotes: &gtk::Box, wide: bool) {
    let rows = std::iter::successors(quotes.first_child(), |row| row.next_sibling());
    rows.enumerate().for_each(|(i, row)| row.set_visible(wide || i < QUOTES));
}
