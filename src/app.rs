use std::{cell::{Cell, RefCell}, collections::HashSet, path::{Path, PathBuf}, rc::Rc};

use gtk4::{self as gtk, gdk, gdk_pixbuf::Pixbuf, gio, glib, prelude::*};

use crate::{
    article::{self, SHELF},
    dither::dither,
    epub::{self, Epub},
    form::Form,
    library::{self, Entry},
    log, markdown,
    panel::{Panel, Row, filled, header, label},
    poster::{self, Poster},
    reader::{Ask, Reader},
    report,
    settings::{self, Settings},
    state::{self, Highlight, State, Summary},
    stats::{self, Period},
    theme::Theme,
    vault::{self, Source},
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
    /// What the vault's reading list says to read now, and a quote to remember.
    trail: gtk::Box,
    again: gtk::Button,
    trailed: RefCell<(Vec<Step>, Option<Quote>)>,
    form: Form,
    /// The numbers panel shows a period or, with a book, everything about it.
    numbers: Panel,
    period: Cell<Period>,
    counted: RefCell<Option<Counted>>,
    /// Book each row of the numbers leads to.
    counts: RefCell<Vec<Option<String>>>,
    poster: gtk::Box,
    picture: gtk::Picture,
    poster_hint: gtk::Label,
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

/// A line of the reading list.
#[derive(Clone, PartialEq)]
struct Step {
    name: String,
    address: String,
    /// Where the book is, if it is in the library, and how much of it was read.
    book: Option<(PathBuf, Option<f64>)>,
}

/// Something highlighted or written a while ago.
#[derive(Clone, PartialEq)]
struct Quote {
    text: String,
    title: String,
    path: PathBuf,
    chapter: usize,
    offset: u64,
}

struct Counted {
    key: String,
    title: String,
    path: Option<PathBuf>,
    /// Whether it was opened from the general numbers, to go back there.
    from_all: bool,
}

/// How long a quote rests before it comes back.
const REST: u64 = 3 * 24 * 60 * 60;

/// A highlight and the book it is from.
struct Kept {
    key: String,
    title: String,
    path: PathBuf,
    highlight: Highlight,
}

const HIGHLIGHT_KEYS: &str = "enter abre · n nota · x apaga · o manda ao obsidian · y copia · esc volta";

fn progress(percent: Option<f64>) -> String {
    percent.map_or_else(|| "novo".into(), |p| format!("{p:.0}%"))
}

/// The address of a saved article. Some books have an address for identifier too.
fn article_address<'a>(path: &Path, key: &'a str) -> Option<&'a str> {
    let saved = path.parent().and_then(Path::file_name).is_some_and(|shelf| shelf == SHELF);
    key.split('|').next().filter(|address| saved && address.starts_with("http"))
}

fn cover_dots(path: &Path, theme: &Theme, height: i32) -> Option<gdk::Texture> {
    let data = Epub::open(path).ok()?.cover()?;
    let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(data));
    let image = Pixbuf::from_stream_at_scale(&stream, -1, height, true, gio::Cancellable::NONE).ok()?;
    let [dark, light] = theme.tones();
    Some(dither(&image, dark, light))
}

/// The book's cover, or a plain one with its name.
fn cover(entry: &Entry, theme: &Theme) -> gtk::Overlay {
    let image = cover_dots(&entry.path, theme, COVER.1);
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
            let picture = gtk::Picture::for_paintable(&image);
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
        let hint = label("hjkl ou setas · enter abre · / busca · n artigo · s números · q sai", "status");
        let trail = vertical("trail");
        let again = gtk::Button::builder().css_classes(["again"]).visible(false).build();
        let (top, _, count) = header("folha");
        home.append(&top);
        let body = vertical("body");
        body.append(&shelf);
        body.append(&empty);
        body.append(&trail);
        body.append(&again);
        body.append(&menu);
        let body = scrolled(&body);
        body.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        body.set_vexpand(true);
        home.append(&body);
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
        let (form, numbers) = (Form::new(), Panel::new());
        let poster = vertical("panel");
        poster.set_visible(false);
        let picture = gtk::Picture::builder().vexpand(true).css_classes(["poster"]).build();
        let poster_hint = label("", "status");
        poster.append(&picture);
        poster.append(&poster_hint);
        for layer in [&highlights.widget, &numbers.widget, &poster, &form.widget, &sheet.widget, &prompt] {
            layers.add_overlay(layer);
        }
        window.set_child(Some(&layers));

        let this = Rc::new(App {
            window, stack, count, covers, empty, menu, list, nothing, search, problem, sheet, highlights, prompt, note,
            highlight_count: label("", "dim"),
            trail, again, form, numbers, poster, picture, poster_hint,
            trailed: RefCell::default(),
            period: Cell::new(Period::this_month()),
            counted: RefCell::default(),
            counts: RefCell::default(),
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
        let items: [(&str, Option<&gtk::Label>, fn(&Rc<App>)); 6] = [
            ("Biblioteca", None, App::show_library),
            ("Guardar artigo", None, |app| app.ask_link()),
            ("Destaques", Some(&this.highlight_count), |app| app.show_highlights(0)),
            ("Estatísticas", None, |app| app.show_numbers(0)),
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
        self.numbers.connect_chosen(move |row| {
            let Some(app) = weak.upgrade() else { return };
            let key = app.counts.borrow().get(row).cloned().flatten();
            key.inspect(|key| app.show_book_numbers(key));
        });
        let weak = Rc::downgrade(self);
        self.again.connect_clicked(move |_| {
            let Some(app) = weak.upgrade() else { return };
            let quote = app.trailed.borrow().1.clone();
            if let Some(quote) = quote {
                app.read(&quote.path);
                app.reader.borrow().iter().for_each(|reader| reader.jump(quote.chapter, &format!("?at={}", quote.offset)));
            }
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
            Key::s => return self.show_numbers(0) == (),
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
        self.refresh_trail(&entries, &state);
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
        let ask = move |what| {
            let Some(app) = weak.upgrade() else { return };
            let reader = app.reader.borrow().clone();
            match (what, reader) {
                (Ask::Note(chapter, offset), Some(reader)) => app.ask_note(&reader.key_in_state(), chapter, offset, ""),
                (Ask::Summary, Some(reader)) => app.ask_summary(&reader),
                _ => {}
            }
        };
        match Reader::open(path, &Theme::load(), &self.settings.get(), ask) {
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
        let open = self.prompt.is_visible() || self.form.is_open() || self.sheet.is_open() || self.poster.is_visible()
            || self.numbers.is_open() || self.highlights.is_open();
        if open && key == Key::Escape {
            self.close_layer();
            return Some(true);
        }
        if self.prompt.is_visible() {
            return Some(false);
        }
        if self.form.is_open() {
            if !matches!(key, Key::Return | Key::KP_Enter) {
                return Some(false);
            }
            if !self.form.next() {
                self.save_summary();
            }
            return Some(true);
        }
        if self.poster.is_visible() {
            match key {
                Key::h | Key::Left => self.show_poster(self.period.get().moved(-1)),
                Key::l | Key::Right => self.show_poster(self.period.get().moved(1)),
                Key::m => self.show_poster(Period::this_month()),
                Key::a => self.show_poster(self.period.get().year()),
                Key::g => self.keep_poster(),
                Key::q => return None,
                _ => {}
            }
            return Some(true);
        }
        if self.numbers.is_open() {
            let period = self.period.get();
            let all = self.counted.borrow().is_none();
            let period = match key {
                Key::h | Key::Left if all => period.moved(-1),
                Key::l | Key::Right if all => period.moved(1),
                Key::m if all => Period::this_month(),
                Key::a if all => period.year(),
                Key::t if all => Period::Always,
                Key::r if all => {
                    self.show_poster(if period == Period::Always { period.year() } else { period });
                    return Some(true);
                }
                _ => return self.numbers.key(key),
            };
            self.period.set(period);
            self.show_all_numbers(0);
            return Some(true);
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
                (Key::o, Some(row)) => self.send_highlights(row),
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
        } else if self.form.is_open() {
            self.form.widget.set_visible(false);
            self.cover_up(false);
            // Only after the last page: with `r` the reader is in the middle of the chapter.
            let reader = self.reader.borrow().clone();
            return reader.iter().for_each(|reader| reader.answered());
        } else if self.sheet.is_open() {
            self.sheet.widget.set_visible(false);
        } else if self.poster.is_visible() {
            self.poster.set_visible(false);
            self.numbers.widget.set_can_focus(true);
            return self.show_all_numbers(0);
        } else if self.numbers.is_open() {
            if self.counted.take().is_some_and(|book| book.from_all) {
                return self.show_all_numbers(0);
            }
            self.numbers.widget.set_visible(false);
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

    /// Adds the book's new highlights to its note.
    fn send_highlights(self: &Rc<Self>, row: usize) {
        let (key, title, path) = {
            let Kept { key, title, path, .. } = &self.kept.borrow()[row];
            (key.clone(), title.clone(), path.clone())
        };
        let author = self.entries.borrow().iter().find(|e| e.key == key).map(|e| e.author.clone()).unwrap_or_default();
        let source = Source { title: &title, author: &author, address: article_address(&path, &key) };
        let new: Vec<_> = self.kept.borrow().iter().filter(|k| k.key == key && !k.highlight.sent).map(|k| k.highlight.clone()).collect();
        self.highlights.set_hint(&if new.is_empty() {
            format!("os destaques de {title} já estão no obsidian")
        } else {
            match self.to_vault(&source, &key, None, &new) {
                Ok((_, note)) => {
                    self.show_highlights(row);
                    format!("{} na nota {note}", if new.len() == 1 { "1 trecho".into() } else { format!("{} trechos", new.len()) })
                }
                Err(e) => e,
            }
        });
    }

    /// Writes in the vault and remembers which highlights are there.
    fn to_vault(&self, source: &Source, key: &str, summary: Option<(&Summary, &str)>, highlights: &[Highlight]) -> Result<(String, String), String> {
        let folder = vault::folder().ok_or("não achei a pasta Leituras no obsidian")?;
        let written = vault::save(&folder, source, summary, highlights).map_err(|e| format!("não consegui escrever no obsidian: {e}"))?;
        let sent = state::change_highlights(&state::file(), key, |all| {
            for highlight in all {
                highlight.sent |= highlights.iter().any(|h| (h.chapter, h.offset) == (highlight.chapter, highlight.offset));
            }
        });
        sent.map_err(|e| format!("não consegui salvar: {e}"))?;
        Ok(written)
    }

    fn ask_summary(self: &Rc<Self>, reader: &Reader) {
        let part = reader.part();
        let state = state::load(&state::file()).unwrap_or_default();
        let key = reader.key_in_state();
        let summary = state.summaries(&key).into_iter().find(|s| s.chapter == *part.files.start()).unwrap_or_default();
        let highlights: Vec<_> = state.highlights(&key).into_iter().filter(|h| part.files.contains(&h.chapter)).collect();
        self.cover_up(true);
        self.form.show(&part.name, &summary, &highlights);
    }

    fn save_summary(self: &Rc<Self>) {
        let Some(reader) = self.reader.borrow().clone() else { return };
        let [idea, tradeoff, seen] = self.form.texts();
        if [&idea, &tradeoff, &seen].iter().all(|text| text.is_empty()) {
            return self.close_layer();
        }
        let part = reader.part();
        let key = reader.key_in_state();
        let state = state::load(&state::file()).unwrap_or_default();
        let chapter = *part.files.start();
        let old = state.summaries(&key).into_iter().find(|s| s.chapter == chapter).unwrap_or_default();
        let mut summary = Summary { chapter, section: part.name.clone(), idea, tradeoff, seen, at: state::now(), block: old.block.clone() };
        // Here first, so that nothing is lost if the vault can't be written.
        if let Err(e) = state::save_summary(&state::file(), &key, &summary) {
            return reader.say(&format!("não consegui salvar o resumo: {e}"));
        }
        let new: Vec<_> = state.highlights(&key).into_iter().filter(|h| part.files.contains(&h.chapter) && !h.sent).collect();
        let (title, author) = (reader.title(), reader.author());
        let source = Source { title: &title, author: &author, address: article_address(&reader.path, &key) };
        let notice = match self.to_vault(&source, &key, Some((&summary, &old.block)), &new) {
            Ok((block, note)) => {
                summary.block = block;
                match state::save_summary(&state::file(), &key, &summary) {
                    Ok(()) => format!("resumo guardado na nota {note}"),
                    Err(e) => format!("resumo na nota, mas não consegui salvar aqui: {e}"),
                }
            }
            Err(e) => format!("resumo guardado só no folha: {e}"),
        };
        self.close_layer();
        reader.say(&notice);
    }

    /// Lines from the reading list and the quote of the day.
    fn refresh_trail(self: &Rc<Self>, entries: &[Entry], state: &State) {
        let list = vault::folder().map(|folder| vault::reading_now(&folder)).unwrap_or_default();
        let steps: Vec<_> = list
            .into_iter()
            .map(|(name, address)| {
                let found = entries.iter().filter(|e| e.error.is_none()).find(|e| {
                    let saved = article_address(&e.path, &e.key).is_some_and(|saved| vault::same_address(saved, &address));
                    saved || vault::same_title(&e.title, &name)
                });
                Step { book: found.map(|e| (e.path.clone(), e.percent)), name, address }
            })
            .collect();
        let now = state::now();
        let mut quotes: Vec<Quote> = vec![];
        for entry in entries.iter().filter(|e| e.error.is_none()) {
            let quote = |text: &str, chapter, offset| Quote {
                text: text.split_whitespace().collect::<Vec<_>>().join(" "),
                title: entry.title.clone(), path: entry.path.clone(), chapter, offset,
            };
            let highlights = state.highlights(&entry.key).into_iter().filter(|h| h.at + REST < now && !h.text.contains('\n'));
            quotes.extend(highlights.map(|h| quote(&h.text, h.chapter, h.offset)));
            let summaries = state.summaries(&entry.key).into_iter().filter(|s| s.at + REST < now && !s.idea.is_empty());
            quotes.extend(summaries.map(|s| quote(&s.idea, s.chapter, 0)));
        }
        // A step this big visits them all in an order that looks random, one a day.
        let today = (now / 86_400) as usize * 7919 % quotes.len().max(1);
        let quote = (!quotes.is_empty()).then(|| quotes.swap_remove(today));
        let trailed = (steps, quote);
        if *self.trailed.borrow() == trailed {
            return;
        }

        clear(&self.trail);
        self.trail.set_visible(!trailed.0.is_empty());
        self.trail.append(&label("Na trilha", "section"));
        for step in &trailed.0 {
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 24);
            let name = label(&step.name, "item");
            name.set_hexpand(true);
            line.append(&name);
            line.append(&label(&match (&step.book, step.address.is_empty()) {
                (Some((_, percent)), _) => progress(*percent),
                (None, false) => "enter baixa".into(),
                (None, true) => "falta em ~/Books".into(),
            }, "dim"));
            let button = gtk::Button::builder().child(&line).sensitive(step.book.is_some() || !step.address.is_empty()).build();
            let (weak, step) = (Rc::downgrade(self), step.clone());
            button.connect_clicked(move |_| {
                let Some(app) = weak.upgrade() else { return };
                match &step.book {
                    Some((path, _)) => app.read(path),
                    None => {
                        app.ask_link();
                        app.note.set_text(&step.address);
                        app.save_article(&step.address);
                    }
                }
            });
            self.trail.append(&button);
        }
        self.again.set_visible(trailed.1.is_some());
        if let Some(quote) = &trailed.1 {
            let text = gtk::Label::builder()
                .label(format!("“{}”\n— {}", quote.text.chars().take(220).collect::<String>(), quote.title))
                .xalign(0.0).wrap(true).lines(4).ellipsize(gtk::pango::EllipsizeMode::End).build();
            self.again.set_child(Some(&text));
        }
        self.trailed.replace(trailed);
    }

    /// The open book's numbers, or everything's on the other screens.
    fn show_numbers(self: &Rc<Self>, selected: usize) {
        self.cover_up(true);
        let reader = self.reader.borrow().clone();
        let Some(reader) = reader else { return self.show_all_numbers(selected) };
        self.counted.replace(Some(Counted {
            key: reader.key_in_state(), title: reader.title(), path: Some(reader.path.clone()), from_all: false,
        }));
        self.fill_book_numbers();
    }

    fn show_all_numbers(self: &Rc<Self>, selected: usize) {
        self.counted.take();
        let period = self.period.get();
        let (rows, books) = report::general(&stats::load(&log::file()), period);
        self.counts.replace(books);
        let nothing = format!("Nenhuma leitura registrada: {}.", report::period_name(period));
        self.numbers.show("Estatísticas", &nothing, "h l muda o período · m mês · a ano · t tudo · enter abre o livro · r retrospectiva", rows, selected);
    }

    fn show_book_numbers(self: &Rc<Self>, key: &str) {
        let known = self.entries.borrow().iter().find(|e| e.key == key).map(|e| (e.title.clone(), e.path.clone()));
        let title = known.as_ref().map_or_else(|| "Livro".into(), |(title, _)| title.clone());
        self.counted.replace(Some(Counted { key: key.into(), title, path: known.map(|(_, path)| path), from_all: true }));
        self.fill_book_numbers();
    }

    fn fill_book_numbers(&self) {
        let counted = self.counted.borrow();
        let Some(Counted { key, title, path, .. }) = &*counted else { return };
        let readings = stats::load(&log::file());
        let pace = stats::pace(&readings, Some(key));
        let position = state::load(&state::file()).unwrap_or_default().position(key);
        let mut chapters = vec![];
        let mut left = None;
        if let Some(mut book) = path.as_ref().and_then(|path| Epub::open(path).ok()) {
            let headings = book.contents();
            let parts = epub::parts(&book.title, &headings, book.spine.len());
            chapters = parts.into_iter().map(|part| (part.name, part.files)).collect();
            let words: Vec<_> = (0..book.spine.len()).map(|chapter| book.words(chapter) as f64).collect();
            if let (Some(pace), Some(percent), true) = (pace, position.percent, position.chapter < words.len()) {
                let (start, end) = (book.progress(position.chapter, 0.0), book.progress(position.chapter, 1.0));
                let here = ((end - percent / 100.0) / (end - start).max(1e-9)).clamp(0.0, 1.0);
                let ahead = words[position.chapter] * here + words[position.chapter + 1..].iter().sum::<f64>();
                left = Some(stats::expected(ahead, 0.0, 0.0, pace));
            }
        }
        let rows = report::book(&readings, key, pace, left, &chapters);
        self.counts.replace(vec![]);
        self.numbers.show(title, "Nenhuma leitura registrada deste livro ainda.", "j k anda · esc volta", rows, 0);
    }

    fn show_poster(self: &Rc<Self>, period: Period) {
        self.period.set(period);
        let readings = stats::load(&log::file());
        let totals = stats::totals(readings.iter().filter(|r| period.has(r.at)));
        self.numbers.widget.set_can_focus(false);
        self.poster.set_visible(true);
        self.picture.set_paintable(gdk::Paintable::NONE);
        if totals.pages == 0 {
            return self.poster_hint.set_text(&format!("nenhuma leitura registrada: {} · h l muda o período · esc volta", report::period_name(period)));
        }
        let state = state::load(&state::file()).unwrap_or_default();
        let theme = Theme::load();
        let entries = self.entries.borrow();
        let entry = |key: &str| entries.iter().find(|e| e.key == key);
        let covers = totals.books.iter().take(4).map(|book| {
            (book.title.clone(), entry(&book.key).and_then(|e| cover_dots(&e.path, &theme, poster::COVER_HEIGHT)))
        }).collect();
        let articles = totals.books.iter().filter(|book| entry(&book.key).is_some_and(|e| article_address(&e.path, &e.key).is_some())).count();
        // The reader's own words first; then the last thing highlighted.
        let ideas = totals.books.iter().flat_map(|book| {
            state.summaries(&book.key).into_iter().filter(|s| !s.idea.is_empty()).map(|s| (s.at, s.idea, book.title.clone()))
        });
        let highlights = totals.books.iter().flat_map(|book| {
            state.highlights(&book.key).into_iter().filter(|h| h.text.chars().count() < 180).map(|h| (h.at, h.text, book.title.clone()))
        });
        let last = |all: Vec<(u64, String, String)>| all.into_iter().filter(|(at, ..)| period.has(*at)).max_by_key(|(at, ..)| *at);
        let quote = last(ideas.collect()).or_else(|| last(highlights.collect()));
        let quote = quote.map(|(_, text, title)| (text.split_whitespace().collect::<Vec<_>>().join(" "), title));
        let page = Poster { period, totals, articles, covers, quote };
        self.picture.set_paintable(poster::draw(&self.window, &theme, &page).as_ref());
        self.poster_hint.set_text("g guarda a imagem · h l muda o período · m mês · a ano · esc volta");
    }

    fn keep_poster(&self) {
        let Some(page) = self.picture.paintable().and_downcast::<gdk::Texture>() else { return };
        let folder = glib::user_special_dir(glib::UserDirectory::Pictures).unwrap_or_else(glib::home_dir);
        let name = match self.period.get() {
            Period::Month(year, month) => format!("folha-{year}-{month:02}.png"),
            Period::Year(year) => format!("folha-{year}.png"),
            Period::Always => "folha.png".into(),
        };
        let path = folder.join(name);
        self.poster_hint.set_text(&match page.save_to_png(&path) {
            Ok(()) => format!("guardada em {}", path.display()),
            Err(_) => format!("não consegui guardar em {}", path.display()),
        });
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
