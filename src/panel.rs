use std::{cell::{Cell, RefCell}, rc::Rc};

use gtk4::{self as gtk, gdk, glib, prelude::*};

pub fn label(text: &str, class: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .css_classes([class])
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build()
}

/// How much of a progress bar to fill. GTK draws an empty one several times thicker, and refuses more than 1.
pub fn filled(percent: f64) -> f64 {
    (percent / 100.0).clamp(0.001, 1.0)
}

/// A screen's name on a striped bar, with room for a detail on the right.
pub fn header(name: &str) -> (gtk::Box, gtk::Label, gtk::Label) {
    let header = gtk::Box::builder().css_classes(["header"]).build();
    let name = label(name, "name");
    let stripes = gtk::Box::builder().css_classes(["stripes"]).hexpand(true).valign(gtk::Align::Center).build();
    let detail = label("", "dim");
    header.append(&name);
    header.append(&stripes);
    header.append(&detail);
    (header, name, detail)
}

#[derive(Default)]
pub struct Row {
    /// Pango markup.
    pub text: String,
    pub detail: String,
    pub depth: usize,
    /// Rows in a sequence with the same section share one heading.
    pub section: String,
    /// Fills a bar next to the detail, in percent.
    pub bar: Option<f64>,
}

/// A list over the page: contents, bookmarks, search, highlights, settings or keys.
pub struct Panel {
    pub widget: gtk::Box,
    name: gtk::Label,
    search: gtk::Entry,
    list: gtk::ListBox,
    rows: gtk::ScrolledWindow,
    nothing: gtk::Label,
    hint: gtk::Label,
    sections: Rc<RefCell<Vec<String>>>,
}

impl Panel {
    pub fn new() -> Self {
        let widget = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .css_classes(["screen", "panel"])
            .visible(false)
            .build();
        let (header, name, _) = header("");
        let search = gtk::Entry::builder().placeholder_text("buscar no livro").visible(false).build();
        let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).build();
        let nothing = label("", "empty");
        nothing.set_valign(gtk::Align::Start);
        nothing.set_ellipsize(gtk::pango::EllipsizeMode::None);
        nothing.set_wrap(true);
        let rows = gtk::ScrolledWindow::builder().child(&list).hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).build();
        let hint = label("", "status");
        widget.append(&header);
        widget.append(&search);
        widget.append(&rows);
        widget.append(&hint);

        let sections: Rc<RefCell<Vec<String>>> = Rc::default();
        let names = sections.clone();
        list.set_header_func(move |row, before| {
            let names = names.borrow();
            let section = |row: &gtk::ListBoxRow| names.get(row.index() as usize).filter(|name| !name.is_empty());
            let name = section(row).filter(|name| before.and_then(section) != Some(name));
            row.set_header(name.map(|name| label(name, "section")).as_ref());
        });
        Panel { widget, name, search, list, rows, nothing, hint, sections }
    }

    /// A short one at the bottom, that leaves the page in sight.
    pub fn sheet() -> Self {
        let panel = Self::new();
        panel.widget.set_css_classes(&["sheet"]);
        panel.widget.set_valign(gtk::Align::End);
        panel.rows.set_propagate_natural_height(true);
        panel.rows.set_max_content_height(420);
        panel
    }

    pub fn connect_chosen(&self, chosen: impl Fn(usize) + 'static) {
        self.list.connect_row_activated(move |_, row| chosen(row.index() as usize));
    }

    pub fn connect_search(&self, search: impl Fn(&str) + 'static) {
        self.search.connect_activate(move |entry| search(&entry.text()));
    }

    pub fn connect_typed(&self, typed: impl Fn(&str) + 'static) {
        self.search.connect_changed(move |entry| typed(&entry.text()));
    }

    pub fn is_open(&self) -> bool {
        self.widget.is_visible()
    }

    fn fill(&self, nothing: &str, rows: Vec<Row>) {
        self.nothing.set_text(nothing);
        self.list.remove_all();
        // GTK removes the placeholder along with the rows.
        self.list.set_placeholder(Some(&self.nothing));
        self.sections.replace(rows.iter().map(|row| row.section.clone()).collect());
        for row in rows {
            let line = gtk::Box::builder().spacing(24).margin_start(24 * row.depth.min(8) as i32).build();
            let text = label("", "text");
            text.set_markup(&row.text);
            text.set_hexpand(true);
            line.append(&text);
            let detail = label(&row.detail, "dim");
            if let Some(percent) = row.bar {
                let bar = gtk::ProgressBar::builder().fraction(filled(percent)).valign(gtk::Align::Center).width_request(260).build();
                line.append(&bar);
                detail.set_width_chars(8);
                detail.set_xalign(1.0);
            }
            line.append(&detail);
            self.list.append(&line);
        }
    }

    pub fn show(&self, name: &str, nothing: &str, hint: &str, rows: Vec<Row>, selected: usize) {
        self.name.set_text(name);
        self.hint.set_text(hint);
        self.search.set_visible(false);
        self.fill(nothing, rows);
        self.widget.set_visible(true);
        self.select(selected);
    }

    /// Markup to read, instead of rows.
    pub fn show_text(&self, name: &str, text: &str, hint: &str) {
        self.show(name, "", hint, vec![], 0);
        self.write(text);
    }

    pub fn write(&self, text: &str) {
        self.nothing.set_markup(text);
        self.rows.vadjustment().set_value(0.0);
    }

    /// An entry that shows something as it is typed in.
    pub fn show_entry(&self, name: &str, what: &str, typed: &str, hint: &str) {
        self.show(name, "", hint, vec![], 0);
        self.search.set_placeholder_text(Some(what));
        self.search.set_visible(true);
        self.search.set_text("");
        self.search.set_text(typed);
        self.search.grab_focus();
        self.search.set_position(-1);
    }

    /// Brings the last search back, to go through its results one by one.
    pub fn show_search(&self) {
        let again = self.name.text() == "Busca" && !self.sections.borrow().is_empty();
        self.name.set_text("Busca");
        self.hint.set_text("enter busca e abre · / muda a busca · esc volta");
        self.search.set_visible(true);
        if !again {
            self.search.set_text("");
            self.fill("Digite e aperte enter.", vec![]);
        }
        self.widget.set_visible(true);
        self.search.grab_focus();
    }

    pub fn show_results(&self, rows: Vec<Row>, limit: usize) {
        let count = rows.len();
        self.fill("Nada encontrado.", rows);
        self.hint.set_text(&match count {
            0 => "enter busca · esc volta".into(),
            count if count == limit => format!("só os primeiros {limit} trechos · enter abre · / muda a busca · esc volta"),
            count => format!("{count} trechos · enter abre · / muda a busca · esc volta"),
        });
        self.select(0);
    }

    pub fn set_hint(&self, hint: &str) {
        self.hint.set_text(hint);
    }

    pub fn focus(&self) {
        self.widget.child_focus(gtk::DirectionType::TabForward);
    }

    pub fn selected(&self) -> Option<usize> {
        self.list.focus_child()?.downcast::<gtk::ListBoxRow>().ok().map(|row| row.index() as usize)
    }

    /// Focuses a row and scrolls to it. An empty list leaves the focus on the search.
    fn select(&self, index: usize) {
        let last = self.sections.borrow().len().saturating_sub(1);
        let Some(row) = self.list.row_at_index(index.min(last) as i32) else {
            if self.search.get_visible() {
                self.search.grab_focus();
            }
            return;
        };
        row.grab_focus();
        // New rows only have a place to scroll to after a frame.
        let (rows, frames) = (self.rows.clone(), Cell::new(0));
        row.add_tick_callback(move |row, _| {
            if frames.replace(frames.get() + 1) == 0 {
                return glib::ControlFlow::Continue;
            }
            if let Some(place) = row.compute_bounds(&rows).filter(|_| row.has_focus()) {
                let scroll = rows.vadjustment();
                scroll.set_value(scroll.value() + f64::from(place.y()) - scroll.page_size() / 3.0);
            }
            glib::ControlFlow::Break
        });
    }

    /// Like `Reader::key`.
    pub fn key(&self, key: gdk::Key) -> Option<bool> {
        use gdk::Key;
        if self.search.get_visible() && self.search.focus_child().is_some() {
            if key == Key::Down {
                self.select(0);
                return Some(true);
            }
            return Some(false);
        }
        let direction = match key {
            Key::j => gtk::DirectionType::Down,
            Key::k => gtk::DirectionType::Up,
            Key::slash if self.search.get_visible() => return Some(self.search.grab_focus()),
            Key::q => return None,
            _ => return Some(false),
        };
        if self.sections.borrow().is_empty() {
            let scroll = self.rows.vadjustment();
            scroll.set_value(scroll.value() + if key == Key::j { 80.0 } else { -80.0 });
        } else {
            self.widget.child_focus(direction);
        }
        Some(true)
    }
}
