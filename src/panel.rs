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

/// Where a row leads: a chapter and a query for the page.
type Target = (usize, String);

pub struct Row {
    /// Pango markup.
    pub text: String,
    pub detail: String,
    pub depth: usize,
    pub target: Option<Target>,
}

/// A list over the page: contents, bookmarks, search or keys.
pub struct Panel {
    pub widget: gtk::Box,
    name: gtk::Label,
    search: gtk::Entry,
    list: gtk::ListBox,
    rows: gtk::ScrolledWindow,
    nothing: gtk::Label,
    targets: Rc<RefCell<Vec<Option<Target>>>>,
}

impl Panel {
    pub fn new() -> Self {
        let widget = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .css_classes(["screen", "panel"])
            .visible(false)
            .build();
        let name = label("", "name");
        let search = gtk::Entry::builder().placeholder_text("buscar no livro").build();
        let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).build();
        let nothing = label("", "empty");
        nothing.set_valign(gtk::Align::Start);
        let rows = gtk::ScrolledWindow::builder().child(&list).vexpand(true).build();
        widget.append(&name);
        widget.append(&search);
        widget.append(&rows);
        widget.append(&label("enter vai · esc volta para a página", "status"));
        Panel { widget, name, search, list, rows, nothing, targets: Rc::default() }
    }

    pub fn connect_chosen(&self, chosen: impl Fn(usize, &str) + 'static) {
        let targets = self.targets.clone();
        self.list.connect_row_activated(move |_, row| {
            let target = targets.borrow().get(row.index() as usize).cloned().flatten();
            if let Some((chapter, target)) = target {
                chosen(chapter, &target);
            }
        });
    }

    pub fn connect_search(&self, search: impl Fn(&str) + 'static) {
        self.search.connect_activate(move |entry| search(&entry.text()));
    }

    fn fill(&self, nothing: &str, rows: Vec<Row>) {
        self.nothing.set_text(nothing);
        self.list.remove_all();
        // GTK removes the placeholder along with the rows.
        self.list.set_placeholder(Some(&self.nothing));
        for row in &rows {
            let line = gtk::Box::builder().spacing(24).margin_start(24 * row.depth.min(8) as i32).build();
            let text = label("", "text");
            text.set_markup(&row.text);
            text.set_hexpand(true);
            line.append(&text);
            line.append(&label(&row.detail, "dim"));
            self.list.append(&line);
        }
        self.targets.replace(rows.into_iter().map(|row| row.target).collect());
    }

    pub fn show(&self, name: &str, nothing: &str, rows: Vec<Row>, selected: usize) {
        self.name.set_text(name);
        self.search.set_visible(false);
        self.fill(nothing, rows);
        self.widget.set_visible(true);
        self.select(selected);
    }

    /// Brings the last search back, to go through its results one by one.
    pub fn show_search(&self) {
        let again = self.name.text() == "busca" && !self.targets.borrow().is_empty();
        self.name.set_text("busca");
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
        if count == limit {
            self.nothing.set_text("");
            self.list.append(&label(&format!("Só os primeiros {limit}. Busque algo mais específico."), "dim"));
        }
        self.select(0);
    }

    /// Focuses a row and scrolls to it. An empty list leaves the focus on the search.
    fn select(&self, index: usize) {
        let Some(row) = self.list.row_at_index(index as i32) else {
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
        self.widget.child_focus(direction);
        Some(true)
    }
}
