use std::{cell::{Cell, RefCell}, collections::HashSet, path::{Path, PathBuf}, rc::Rc};

use gtk4::{self as gtk, gdk, gdk_pixbuf::Pixbuf, gio, glib, prelude::*};

use crate::{
    article,
    dither::dither,
    epub,
    library::{self, Entry},
    markdown,
    panel::{Panel, Row, filled, header, label},
    reader::Reader,
    settings::{self, Settings},
    state::{self, Highlight},
    theme::Theme,
};

const COVER: (i32, i32) = (150, 225);
const RECENT: usize = 8;

/// The one window: home, library and reader take turns in it.
pub struct App {
    pub window: gtk::ApplicationWindow,
    stack: gtk::Stack,
    count: gtk::Label,
    covers: gtk::Box,
    empty: gtk::Label,
    menu: gtk::Box,
    highlight_count: gtk::Label,
    list: gtk::ListBox,
    nothing: gtk::Label,
    search: gtk::Entry,
    problem: gtk::Label,
    /// What the screens show, to leave them alone when nothing changed.
    entries: RefCell<Vec<Entry>>,
    reader: RefCell<Option<Rc<Reader>>>,
    settings: Cell<Settings>,
    sheet: Panel,
    highlights: Panel,
    /// What the highlights panel shows, and the row waiting for a second `x`.
    kept: RefCell<Vec<Kept>>,
    dropping: Cell<Option<usize>>,
    prompt: gtk::Box,
    note: gtk::Entry,
    /// Book, chapter and offset of the highlight whose note is being written.
    noting: RefCell<Option<(String, usize, u64)>>,
    prompt_hint: gtk::Label,
    /// Whether the prompt is asking for an article's address.
    linking: Cell<bool>,
    downloading: Cell<bool>,
    /// The article just saved, to open with an empty address.
    saved: RefCell<Option<PathBuf>>,
}

/// A highlight and the book it is from.
struct Kept {
    key: String,
    title: String,
    path: PathBuf,
    highlight: Highlight,
}

const HIGHLIGHT_KEYS: &str = "enter abre · n nota · x apaga · y copia o livro em markdown · esc volta";

fn progress(percent: Option<f64>) -> String {
    percent.map_or_else(|| "novo".into(), |p| format!("{p:.0}%"))
}

/// The book's cover, or a plain one with its name.
fn cover(entry: &Entry, theme: &Theme) -> gtk::Overlay {
    let image = epub::Epub::open(&entry.path).ok().and_then(|mut book| book.cover()).and_then(|data| {
        let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(data));
        Pixbuf::from_stream_at_scale(&stream, -1, COVER.1, true, gio::Cancellable::NONE).ok()
    });
    // Same height for all, each with its own width, like on a shelf.
    let width = image.as_ref().map_or(COVER.0, |i| i.width().clamp(COVER.0 / 2, COVER.1));
    let plain = gtk::Label::builder()
        .label(format!("{}\n\n{}", entry.title, entry.author))
        .css_classes(["plain-cover"])
        .max_width_chars(1)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .lines(9)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build();
    let overlay = gtk::Overlay::builder()
        .css_classes(["cover"])
        .halign(gtk::Align::Start)
        .width_request(width)
        .height_request(COVER.1)
        .build();
    match image {
        Some(image) => {
            let [dark, light] = theme.tones();
            let picture = gtk::Picture::for_paintable(&dither(&image, dark, light));
            picture.set_content_fit(gtk::ContentFit::Cover);
            picture.set_overflow(gtk::Overflow::Hidden);
            overlay.add_overlay(&picture);
        }
        None => overlay.set_child(Some(&plain)),
    }
    overlay
}

fn clear(container: &impl IsA<gtk::Widget>) {
    while let Some(child) = container.first_child() {
        child.unparent();
    }
}

fn scrolled(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder().child(child).build()
}

impl App {
    pub fn new(app: &gtk::Application) -> Rc<Self> {
        let vertical = |class: &str| {
            gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes([class]).build()
        };

        let home = vertical("screen");
        let covers = gtk::Box::builder().spacing(28).css_classes(["covers"]).build();
        let shelf = scrolled(&covers);
        shelf.set_policy(gtk::PolicyType::External, gtk::PolicyType::Never);
        let empty = gtk::Label::builder()
            .label("Nenhum livro ainda.\n\nColoque arquivos .epub em ~/Books e eles aparecem aqui.")
            .xalign(0.0)
            .css_classes(["empty"])
            .build();
        let menu = vertical("menu");
        let hint = label("hjkl ou setas · enter abre · / busca · n artigo · q sai", "status");
        hint.set_valign(gtk::Align::End);
        hint.set_vexpand(true);
        let (top, _, count) = header("folha");
        home.append(&top);
        home.append(&shelf);
        home.append(&empty);
        home.append(&menu);
        home.append(&hint);

        let shelves = vertical("screen");
        let search = gtk::Entry::builder().placeholder_text("buscar por título, autor ou estante").build();
        let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).build();
        let nothing = gtk::Label::builder().label("Nenhum livro encontrado.").xalign(0.0).valign(gtk::Align::Start).css_classes(["empty"]).build();
        let books = scrolled(&list);
        books.set_vexpand(true);
        shelves.append(&header("Biblioteca").0);
        shelves.append(&search);
        shelves.append(&books);
        shelves.append(&label("enter abre · / busca · n artigo · esc volta · q sai", "status"));

        let problem = gtk::Label::builder().wrap(true).css_classes(["empty"]).focusable(true).build();
        let stack = gtk::Stack::new();
        stack.add_named(&home, Some("home"));
        stack.add_named(&shelves, Some("library"));
        stack.add_named(&problem, Some("problem"));
        let window = gtk::ApplicationWindow::builder()
            .application(app)
            .title("folha")
            .default_width(1000)
            .default_height(800)
            .build();

        let sheet = Panel::sheet();
        let highlights = Panel::new();
        let note = gtk::Entry::builder().placeholder_text("nota").hexpand(true).build();
        let prompt = vertical("sheet");
        prompt.set_valign(gtk::Align::End);
        prompt.set_visible(false);
        prompt.append(&note);
        let prompt_hint = label("", "status");
        prompt.append(&prompt_hint);
        let layers = gtk::Overlay::builder().child(&stack).build();
        for layer in [&highlights.widget, &sheet.widget, &prompt] {
            layers.add_overlay(layer);
        }
        window.set_child(Some(&layers));

        let this = Rc::new(App {
            window, stack, count, covers, empty, menu, list, nothing, search, problem, sheet, highlights, prompt, note,
            highlight_count: label("", "dim"),
            settings: Cell::new(Settings::load(&state::file())),
            kept: RefCell::default(),
            dropping: Cell::new(None),
            noting: RefCell::default(),
            prompt_hint,
            linking: Cell::new(false),
            downloading: Cell::new(false),
            saved: RefCell::default(),
            entries: RefCell::default(),
            reader: RefCell::default(),
        });
        let items: [(&str, Option<&gtk::Label>, fn(&Rc<App>)); 5] = [
            ("Biblioteca", None, App::show_library),
            ("Guardar artigo", None, |app| app.ask_link()),
            ("Destaques", Some(&this.highlight_count), |app| app.show_highlights(0)),
            ("Ajustes", None, |app| app.show_settings(0)),
            ("Sair", None, |app| app.window.close()),
        ];
        for (name, detail, action) in items {
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            let name = label(name, "item");
            name.set_hexpand(true);
            line.append(&name);
            detail.inspect(|detail| line.append(*detail));
            let item = gtk::Button::builder().child(&line).build();
            let weak = Rc::downgrade(&this);
            item.connect_clicked(move |_| {
                weak.upgrade().inspect(action);
            });
            this.menu.append(&item);
        }
        this.connect();
        this.refresh();
        this
    }

    fn connect(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.list.connect_row_activated(move |_, row| {
            let Some(app) = weak.upgrade() else { return };
            let path = app.entries.borrow().get(row.index() as usize).map(|e| e.path.clone());
            path.inspect(|path| app.read(path));
        });
        let weak = Rc::downgrade(self);
        self.list.set_filter_func(move |row| {
            let Some(app) = weak.upgrade() else { return true };
            let wanted = app.search.text().to_lowercase();
            app.entries.borrow().get(row.index() as usize).is_some_and(|e| {
                let text = format!("{} {} {}", e.title, e.author, e.shelf).to_lowercase();
                wanted.split_whitespace().all(|word| text.contains(word))
            })
        });
        let weak = Rc::downgrade(self);
        self.list.set_header_func(move |row, before| {
            let Some(app) = weak.upgrade() else { return };
            let entries = app.entries.borrow();
            let shelf = |row: &gtk::ListBoxRow| entries.get(row.index() as usize).map(|e| e.shelf.clone());
            let name = shelf(row).filter(|_| before.is_none_or(|before| shelf(before) != shelf(row)));
            let header = name.map(|name| label(if name.is_empty() { "~/Books" } else { &name }, "section"));
            row.set_header(header.as_ref());
        });
        let list = self.list.clone();
        self.search.connect_changed(move |_| list.invalidate_filter());
        let weak = Rc::downgrade(self);
        self.search.connect_activate(move |_| {
            weak.upgrade().inspect(|app| app.focus_first_match());
        });

        let weak = Rc::downgrade(self);
        self.highlights.connect_chosen(move |row| {
            weak.upgrade().inspect(|app| app.open_highlight(row));
        });
        let weak = Rc::downgrade(self);
        self.sheet.connect_chosen(move |_| {
            weak.upgrade().inspect(|app| app.close_layer());
        });
        let weak = Rc::downgrade(self);
        self.note.connect_activate(move |note| {
            let Some(app) = weak.upgrade() else { return };
            if app.linking.get() {
                app.save_article(&note.text());
            } else {
                app.save_note(&note.text());
            }
        });

        // Books dropped in the folder show up when the window gets the focus back.
        let weak = Rc::downgrade(self);
        self.window.connect_is_active_notify(move |window| {
            let Some(app) = weak.upgrade() else { return };
            match &*app.reader.borrow() {
                Some(reader) => reader.run_clock(),
                None if window.is_active() => app.refresh(),
                None => {}
            }
        });
        let weak = Rc::downgrade(self);
        self.stack.connect_can_focus_notify(move |_| {
            weak.upgrade().inspect(|app| app.reader.borrow().iter().for_each(|reader| reader.run_clock()));
        });
        let weak = Rc::downgrade(self);
        self.window.connect_close_request(move |_| {
            weak.upgrade().inspect(|app| app.reader.borrow().iter().for_each(|reader| reader.close_visit()));
            glib::Propagation::Proceed
        });

        let keys = gtk::EventControllerKey::new();
        // Before the web view, which would swallow them.
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, modifiers| match weak.upgrade() {
            Some(app) if app.key(key, modifiers) => glib::Propagation::Stop,
            _ => glib::Propagation::Proceed,
        });
        self.window.add_controller(keys);
    }

    /// Whether the key was ours.
    fn key(self: &Rc<Self>, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
        use gdk::{Key, ModifierType as Mod};
        if modifiers.intersects(Mod::CONTROL_MASK | Mod::ALT_MASK | Mod::SUPER_MASK) {
            return false;
        }
        if let Some(handled) = self.layer_key(key) {
            return handled;
        }
        let reader = self.reader.borrow().clone();
        if let Some(handled) = reader.and_then(|r| r.key(key, modifiers.contains(Mod::SHIFT_MASK))) {
            return handled;
        }
        let screen = self.stack.visible_child_name();
        let in_library = screen.as_deref() == Some("library");
        if in_library && self.search.focus_child().is_some() {
            match key {
                Key::Escape => {
                    self.search.set_text("");
                    self.focus_first_match();
                }
                Key::Down => self.focus_first_match(),
                _ => return false,
            }
            return true;
        }
        match key {
            Key::q => return self.window.close() == (),
            Key::a => return self.show_settings(0) == (),
            Key::d => return self.show_highlights(0) == (),
            Key::plus | Key::equal | Key::KP_Add => return self.change_setting(settings::SIZE, 1) == (),
            Key::minus | Key::KP_Subtract => return self.change_setting(settings::SIZE, -1) == (),
            Key::Escape if screen.as_deref() != Some("home") => return self.show_home() == (),
            _ => {}
        }
        if self.reader.borrow().is_some() {
            return false;
        }
        let direction = match key {
            Key::h => gtk::DirectionType::Left,
            Key::j => gtk::DirectionType::Down,
            Key::k => gtk::DirectionType::Up,
            Key::l => gtk::DirectionType::Right,
            Key::n => return self.ask_link() == (),
            Key::slash => {
                if !in_library {
                    self.show_library();
                }
                self.search.grab_focus();
                return true;
            }
            _ => return false,
        };
        self.window.child_focus(direction);
        true
    }

    /// Reads the folder again and redraws the screens if something changed.
    fn refresh(self: &Rc<Self>) {
        let state = state::load(&state::file()).unwrap_or_default();
        let entries = library::scan(&library::folder(), &state);
        let count = |n: usize, one: &str, many: &str| match n {
            0 => String::new(),
            1 => format!("1 {one}"),
            n => format!("{n} {many}"),
        };
        self.count.set_text(&count(entries.len(), "livro", "livros"));
        let highlights = entries.iter().map(|e| state.highlights(&e.key).len()).sum();
        self.highlight_count.set_text(&count(highlights, "trecho", "trechos"));
        if *self.entries.borrow() == entries {
            return;
        }
        let recent = library::recent(&entries, RECENT);
        *self.entries.borrow_mut() = entries;

        clear(&self.covers);
        let theme = Theme::load();
        for entry in &recent {
            let card = gtk::Box::new(gtk::Orientation::Vertical, 4);
            card.append(&cover(entry, &theme));
            let bar = gtk::ProgressBar::new();
            bar.set_fraction(filled(entry.percent.unwrap_or(0.0)));
            bar.set_visible(entry.percent.is_some());
            card.append(&bar);
            let title = label(&entry.title, "title");
            title.set_max_width_chars(1);
            card.append(&title);
            card.append(&label(&progress(entry.percent), "dim"));
            let button = gtk::Button::builder().child(&card).tooltip_text(&entry.title).build();
            let (weak, path) = (Rc::downgrade(self), entry.path.clone());
            button.connect_clicked(move |_| {
                weak.upgrade().inspect(|app| app.read(&path));
            });
            self.covers.append(&button);
        }
        self.covers.set_visible(!recent.is_empty());
        self.empty.set_visible(recent.is_empty());

        self.list.remove_all();
        // GTK removes the placeholder along with the rows.
        self.list.set_placeholder(Some(&self.nothing));
        for entry in &*self.entries.borrow() {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 24);
            let title = label(&entry.title, "title");
            title.set_hexpand(true);
            row.append(&title);
            row.append(&label(entry.error.as_deref().unwrap_or(&entry.author), "dim"));
            let read = if entry.error.is_some() { "erro".into() } else { progress(entry.percent) };
            let read = gtk::Label::builder().label(read).width_chars(5).xalign(1.0).build();
            row.append(&read);
            self.list.append(&row);
        }
        if self.stack.visible_child_name().as_deref() == Some("home") {
            self.focus_home();
        }
    }

    fn show(&self, screen: &str, title: &str) {
        self.stack.set_visible_child_name(screen);
        self.window.set_title(Some(title));
    }

    pub fn show_home(self: &Rc<Self>) {
        self.show("home", "folha");
        self.close_book();
        self.refresh();
        self.focus_home();
    }

    /// Selects the last book read, or the menu when there are no books.
    fn focus_home(&self) {
        self.covers.first_child().or(self.menu.first_child()).inspect(|first| {
            first.grab_focus();
        });
    }

    fn show_library(self: &Rc<Self>) {
        self.search.set_text("");
        self.show("library", "biblioteca · folha");
        self.focus_first_match();
    }

    fn focus_first_match(&self) {
        let mut rows = (0..).map_while(|i| self.list.row_at_index(i));
        rows.find(|row| row.is_child_visible()).inspect(|row| {
            row.grab_focus();
        });
    }

    fn close_book(&self) {
        if let Some(reader) = self.reader.take() {
            reader.close_visit();
            self.stack.remove(&reader.widget);
        }
    }

    pub fn read(self: &Rc<Self>, path: &Path) {
        self.close_book();
        let weak = Rc::downgrade(self);
        let ask_note = move |chapter, offset| {
            if let Some(app) = weak.upgrade() {
                let key = app.reader.borrow().as_ref().map(|reader| reader.key_in_state());
                key.inspect(|key| app.ask_note(key, chapter, offset, ""));
            }
        };
        match Reader::open(path, &Theme::load(), &self.settings.get(), ask_note) {
            Ok(reader) => {
                self.stack.add_named(&reader.widget, Some("reader"));
                self.show("reader", &format!("{} · folha", reader.title()));
                reader.focus();
                self.reader.replace(Some(reader));
            }
            Err(e) => {
                self.problem.set_label(&format!("{}\n\n{e}\n\nesc volta", path.display()));
                self.show("problem", "folha");
                self.problem.grab_focus();
            }
        }
    }

    /// The panels over everything: note, settings and highlights. Like `Reader::key`.
    fn layer_key(self: &Rc<Self>, key: gdk::Key) -> Option<bool> {
        use gdk::Key;
        let open = self.prompt.is_visible() || self.sheet.is_open() || self.highlights.is_open();
        if open && key == Key::Escape {
            self.close_layer();
            return Some(true);
        }
        if self.prompt.is_visible() {
            return Some(false);
        }
        if self.sheet.is_open() {
            let step = match key {
                Key::h | Key::Left | Key::minus => -1,
                Key::l | Key::Right | Key::plus | Key::equal => 1,
                Key::a => {
                    self.close_layer();
                    return Some(true);
                }
                _ => return self.sheet.key(key),
            };
            let choice = self.sheet.selected().unwrap_or(0);
            self.change_setting(choice, step);
            self.show_settings(choice);
            return Some(true);
        }
        if self.highlights.is_open() {
            let row = self.highlights.selected();
            if key != Key::x && self.dropping.take().is_some() {
                self.highlights.set_hint(HIGHLIGHT_KEYS);
            }
            match (key, row) {
                (Key::n, Some(row)) => {
                    let (key, highlight) = {
                        let kept = &self.kept.borrow()[row];
                        (kept.key.clone(), kept.highlight.clone())
                    };
                    self.ask_note(&key, highlight.chapter, highlight.offset, &highlight.note);
                }
                (Key::x, Some(row)) => self.drop_highlight(row),
                (Key::y, Some(row)) => self.copy_highlights(row),
                _ => return self.highlights.key(key),
            }
            return Some(true);
        }
        None
    }

    /// Keeps the focus out of what is under a panel, or gives it back.
    fn cover_up(&self, covered: bool) {
        self.stack.set_can_focus(!covered);
        if covered {
            return;
        }
        match &*self.reader.borrow() {
            Some(reader) => reader.focus(),
            None if self.stack.visible_child_name().as_deref() == Some("home") => self.focus_home(),
            None => self.focus_first_match(),
        }
    }

    /// Closes the panel on top.
    fn close_layer(self: &Rc<Self>) {
        if self.prompt.is_visible() {
            self.prompt.set_visible(false);
            self.noting.take();
            self.linking.set(false);
            self.highlights.widget.set_can_focus(true);
            if self.highlights.is_open() {
                return self.highlights.focus();
            }
        } else if self.sheet.is_open() {
            self.sheet.widget.set_visible(false);
        } else {
            self.highlights.widget.set_visible(false);
        }
        self.cover_up(false);
    }

    fn show_settings(self: &Rc<Self>, selected: usize) {
        let row = |(name, value): (&str, &str)| Row {
            text: name.into(),
            detail: format!("‹ {value} ›"),
            ..Row::default()
        };
        let rows = self.settings.get().rows().map(row).collect();
        self.cover_up(true);
        self.sheet.show("Ajustes", "", "j k escolhe · h l muda · esc fecha", rows, selected);
    }

    fn change_setting(&self, choice: usize, step: isize) {
        let mut settings = self.settings.get();
        if let Err(e) = settings.change(choice, step, &state::file()) {
            eprintln!("folha: não consegui salvar o ajuste: {e}");
        }
        self.settings.set(settings);
        self.dress();
    }

    /// The covers are drawn in the theme's colors too.
    pub fn theme_changed(self: &Rc<Self>) {
        self.dress();
        self.entries.take();
        // With a book open, they wait for the home screen.
        if self.reader.borrow().is_none() {
            self.refresh();
        }
    }

    fn dress(&self) {
        if let Some(reader) = &*self.reader.borrow() {
            reader.dress(&Theme::load(), &self.settings.get());
        }
    }

    /// The open book's highlights, or everyone's on the other screens.
    fn show_highlights(self: &Rc<Self>, selected: usize) {
        let state = state::load(&state::file()).unwrap_or_default();
        let of_book = |key: String, title: String, path: PathBuf| {
            let highlights = state.highlights(&key).into_iter();
            highlights.map(move |highlight| Kept { key: key.clone(), title: title.clone(), path: path.clone(), highlight })
        };
        let kept: Vec<Kept> = match &*self.reader.borrow() {
            Some(reader) => of_book(reader.key_in_state(), reader.title(), reader.path.clone()).collect(),
            None => {
                let entries = self.entries.borrow();
                let mut seen = HashSet::new();
                // The same book may be in two shelves.
                let books = entries.iter().filter(|e| seen.insert(e.key.clone()));
                books.flat_map(|e| of_book(e.key.clone(), e.title.clone(), e.path.clone())).collect()
            }
        };
        let rows = kept
            .iter()
            .map(|Kept { title, highlight, .. }| {
                let text = highlight.text.split_whitespace().collect::<Vec<_>>().join(" ");
                let note = Some(&highlight.note).filter(|note| !note.is_empty());
                let note = note.map(|note| format!("\n<i>{}</i>", glib::markup_escape_text(note))).unwrap_or_default();
                Row {
                    text: format!("{}{note}", glib::markup_escape_text(&text)),
                    detail: format!("{:.0}%", highlight.percent),
                    section: title.clone(),
                    ..Row::default()
                }
            })
            .collect();
        self.kept.replace(kept);
        self.dropping.set(None);
        self.cover_up(true);
        let nothing = "Nenhum destaque. Lendo um livro, v escolhe um trecho e enter destaca.";
        self.highlights.show("Destaques", nothing, HIGHLIGHT_KEYS, rows, selected);
    }

    fn open_highlight(self: &Rc<Self>, row: usize) {
        let Some((path, chapter, target)) = self.kept.borrow().get(row).map(|Kept { path, highlight: h, .. }| {
            (path.clone(), h.chapter, format!("?at={}", h.offset))
        }) else {
            return;
        };
        self.close_layer();
        if self.reader.borrow().is_none() {
            self.read(&path);
        }
        if let Some(reader) = &*self.reader.borrow() {
            reader.jump(chapter, &target);
        }
    }

    fn drop_highlight(self: &Rc<Self>, row: usize) {
        if self.dropping.replace(Some(row)) != Some(row) {
            return self.highlights.set_hint("x de novo apaga o destaque · qualquer outra tecla desiste");
        }
        let (key, place) = {
            let Kept { key, highlight, .. } = &self.kept.borrow()[row];
            (key.clone(), (highlight.chapter, highlight.offset))
        };
        let dropped = state::change_highlights(&state::file(), &key, |all| {
            all.retain(|h| (h.chapter, h.offset) != place);
        });
        self.highlights_changed(dropped, row);
    }

    /// Shows the panel and the page as they are now, or why the change wasn't saved.
    fn highlights_changed(self: &Rc<Self>, saved: std::io::Result<()>, row: usize) {
        if self.highlights.is_open() {
            self.show_highlights(row);
        }
        if let Err(e) = saved {
            eprintln!("folha: não consegui salvar os destaques: {e}");
            self.highlights.set_hint(&format!("não consegui salvar: {e}"));
        }
        if let Some(reader) = &*self.reader.borrow() {
            reader.paint();
        }
    }

    fn copy_highlights(&self, row: usize) {
        let kept = self.kept.borrow();
        let Kept { key, title, .. } = &kept[row];
        let book: Vec<_> = kept.iter().filter(|k| k.key == *key).map(|k| k.highlight.clone()).collect();
        self.window.clipboard().set_text(&markdown::export(&book));
        self.highlights.set_hint(&format!("{} copiados de {title} · cole na sua nota", book.len()));
    }

    fn ask_note(&self, key: &str, chapter: usize, offset: u64, note: &str) {
        self.noting.replace(Some((key.to_owned(), chapter, offset)));
        self.ask("nota", note, "enter salva · esc deixa como estava");
    }

    fn ask(&self, what: &str, text: &str, hint: &str) {
        self.note.set_placeholder_text(Some(what));
        self.note.set_text(text);
        self.prompt_hint.set_text(hint);
        self.stack.set_can_focus(false);
        self.highlights.widget.set_can_focus(false);
        self.prompt.set_visible(true);
        self.note.grab_focus();
        self.note.set_position(-1);
    }

    /// Asks for an article's address, offering the one just copied.
    fn ask_link(self: &Rc<Self>) {
        self.linking.set(true);
        self.saved.take();
        let hint = if self.downloading.get() { "ainda baixando o anterior…" } else { "enter guarda o artigo · esc volta" };
        self.ask("endereço do artigo", "", hint);
        let app = self.clone();
        self.window.clipboard().read_text_async(gio::Cancellable::NONE, move |text| {
            let copied = text.ok().flatten().filter(|text| text.contains("://"));
            if let Some(url) = copied.and_then(|text| article::address(&text)).filter(|_| app.linking.get()) {
                if app.note.text().is_empty() {
                    app.note.set_text(&url);
                    app.note.set_position(-1);
                }
            }
        });
    }

    fn save_article(self: &Rc<Self>, text: &str) {
        if self.downloading.get() {
            return;
        }
        if let Some(path) = self.saved.take().filter(|_| text.trim().is_empty()) {
            self.close_layer();
            return self.read(&path);
        }
        let Some(url) = article::address(text) else {
            return self.prompt_hint.set_text("isso não parece um endereço · esc volta");
        };
        self.downloading.set(true);
        self.prompt_hint.set_text("baixando…");
        let app = self.clone();
        glib::spawn_future_local(async move {
            let saved = article::save(&url).await;
            app.downloading.set(false);
            if app.reader.borrow().is_none() {
                app.refresh();
            }
            let hint = match &saved {
                Ok((path, missing)) => {
                    let name = path.file_stem().unwrap_or_default().to_string_lossy();
                    let images = match missing {
                        0 => String::new(),
                        1 => " · 1 imagem não baixou".into(),
                        n => format!(" · {n} imagens não baixaram"),
                    };
                    format!("enter abre · guardado em {}: {name}{images}", article::SHELF)
                }
                Err(e) => format!("{e} · esc volta"),
            };
            if !app.linking.get() {
                // Closed while downloading. The article shows up in the library by itself.
                return if saved.is_err() { eprintln!("folha: {url}: {hint}") };
            }
            app.prompt_hint.set_text(&hint);
            if let Ok((path, _)) = saved {
                app.note.set_text("");
                app.saved.replace(Some(path));
            }
            app.note.grab_focus();
        });
    }

    fn save_note(self: &Rc<Self>, note: &str) {
        let Some((key, chapter, offset)) = self.noting.take() else { return };
        let row = self.kept.borrow().iter().position(|k| {
            k.key == key && (k.highlight.chapter, k.highlight.offset) == (chapter, offset)
        });
        let saved = state::change_highlights(&state::file(), &key, |all| {
            let highlight = all.iter_mut().find(|h| (h.chapter, h.offset) == (chapter, offset));
            highlight.into_iter().for_each(|h| h.note = note.trim().to_owned());
        });
        self.close_layer();
        self.highlights_changed(saved, row.unwrap_or(0));
    }
}
