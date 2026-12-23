mod epub;
mod library;
mod reader;
mod state;
mod theme;

use std::{cell::{Cell, RefCell}, path::Path, rc::Rc, time::Duration};

use gtk4::{self as gtk, gdk, gdk_pixbuf::Pixbuf, gio, glib, prelude::*};
use library::Entry;
use reader::Reader;
use theme::Theme;

const APP_ID: &str = "dev.pmota.folha";
const COVER: (i32, i32) = (150, 225);
const RECENT: usize = 8;

/// The one window: home, library and reader take turns in it.
struct App {
    window: gtk::ApplicationWindow,
    stack: gtk::Stack,
    covers: gtk::Box,
    empty: gtk::Label,
    menu: gtk::Box,
    list: gtk::ListBox,
    search: gtk::Entry,
    problem: gtk::Label,
    /// What the screens show, to leave them alone when nothing changed.
    entries: RefCell<Vec<Entry>>,
    reader: RefCell<Option<Rc<Reader>>>,
}

fn label(text: &str, class: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .css_classes([class])
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build()
}

fn progress(percent: Option<f64>) -> String {
    percent.map_or_else(|| "novo".into(), |p| format!("{p:.0}%"))
}

/// The book's cover, or a plain one with its name.
fn cover(entry: &Entry) -> gtk::Overlay {
    let image = epub::Epub::open(&entry.path).ok().and_then(|mut book| book.cover()).and_then(|data| {
        let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(data));
        // Twice the size, to stay sharp on a scaled screen.
        Pixbuf::from_stream_at_scale(&stream, -1, COVER.1 * 2, true, gio::Cancellable::NONE).ok()
    });
    // Same height for all, each with its own width, like on a shelf.
    let width = image.as_ref().map_or(COVER.0, |i| (i.width() / 2).clamp(COVER.0 / 2, COVER.1));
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
            let picture = gtk::Picture::for_paintable(&gdk::Texture::for_pixbuf(&image));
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
    fn new(app: &gtk::Application) -> Rc<Self> {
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
        let hint = label("setas ou hjkl · enter abre · / busca · q sai", "status");
        hint.set_valign(gtk::Align::End);
        hint.set_vexpand(true);
        home.append(&label("folha", "name"));
        home.append(&shelf);
        home.append(&empty);
        home.append(&menu);
        home.append(&hint);

        let shelves = vertical("screen");
        let search = gtk::Entry::builder().placeholder_text("/ buscar por título, autor ou estante").build();
        let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).build();
        let nothing = gtk::Label::builder().label("Nenhum livro encontrado.").xalign(0.0).css_classes(["empty"]).build();
        list.set_placeholder(Some(&nothing));
        let books = scrolled(&list);
        books.set_vexpand(true);
        shelves.append(&label("biblioteca", "name"));
        shelves.append(&search);
        shelves.append(&books);
        shelves.append(&label("enter abre · / busca · esc volta · q sai", "status"));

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
            .child(&stack)
            .build();

        let this = Rc::new(App {
            window, stack, covers, empty, menu, list, search, problem,
            entries: RefCell::default(),
            reader: RefCell::default(),
        });
        for (name, action) in [("Biblioteca", App::show_library as fn(&Rc<App>)), ("Sair", |app| app.window.close())] {
            let item = gtk::Button::builder().child(&label(name, "item")).halign(gtk::Align::Start).build();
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
            let header = name.map(|name| label(if name.is_empty() { "~/Books" } else { &name }, "shelf"));
            row.set_header(header.as_ref());
        });
        let list = self.list.clone();
        self.search.connect_changed(move |_| list.invalidate_filter());
        let weak = Rc::downgrade(self);
        self.search.connect_activate(move |_| {
            weak.upgrade().inspect(|app| app.focus_first_match());
        });

        // Books dropped in the folder show up when the window gets the focus back.
        let weak = Rc::downgrade(self);
        self.window.connect_is_active_notify(move |window| {
            if window.is_active() {
                weak.upgrade().filter(|app| app.reader.borrow().is_none()).inspect(|app| app.refresh());
            }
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
            Key::Escape if screen.as_deref() != Some("home") => return self.show_home() == (),
            _ => {}
        }
        if let Some(reader) = &*self.reader.borrow() {
            match key {
                Key::space if modifiers.contains(Mod::SHIFT_MASK) => reader.turn(-1),
                Key::j | Key::l | Key::space | Key::Down | Key::Right | Key::Page_Down => reader.turn(1),
                Key::k | Key::h | Key::Up | Key::Left | Key::Page_Up => reader.turn(-1),
                _ => return false,
            }
            return true;
        }
        let direction = match key {
            Key::h => gtk::DirectionType::Left,
            Key::j => gtk::DirectionType::Down,
            Key::k => gtk::DirectionType::Up,
            Key::l => gtk::DirectionType::Right,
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
        if *self.entries.borrow() == entries {
            return;
        }
        let recent = library::recent(&entries, RECENT);
        *self.entries.borrow_mut() = entries;

        clear(&self.covers);
        for entry in &recent {
            let card = gtk::Box::new(gtk::Orientation::Vertical, 4);
            card.append(&cover(entry));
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

    fn show_home(self: &Rc<Self>) {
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
            self.stack.remove(&reader.widget);
        }
    }

    fn read(self: &Rc<Self>, path: &Path) {
        self.close_book();
        match Reader::open(path, &Theme::load()) {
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
}

/// Colors the window now and again whenever the Omarchy theme changes.
fn follow_theme(gtk_app: &gtk::Application, current: Rc<RefCell<Option<Rc<App>>>>) {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(&Theme::load().window_css());
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&display, &provider, gtk::STYLE_PROVIDER_PRIORITY_USER);
    }
    let folder = gio::File::for_path(theme::dir());
    let Ok(monitor) = folder.monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE) else {
        return;
    };
    let pending = Rc::new(Cell::new(false));
    monitor.connect_changed(move |_, _, _, _| {
        // One switch fires many events; read the theme once they settle.
        if pending.replace(true) {
            return;
        }
        let (pending, current, provider) = (pending.clone(), current.clone(), provider.clone());
        glib::timeout_add_local_once(Duration::from_millis(200), move || {
            pending.set(false);
            let theme = Theme::load();
            provider.load_from_string(&theme.window_css());
            if let Some(reader) = current.borrow().as_ref().and_then(|app| app.reader.borrow().clone()) {
                reader.dress(&theme);
            }
        });
    });
    // The monitor stops when dropped, so it lives as long as the app.
    gtk_app.connect_shutdown(move |_| {
        monitor.cancel();
    });
}

fn main() -> glib::ExitCode {
    let gtk_app = gtk::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();
    let current: Rc<RefCell<Option<Rc<App>>>> = Rc::default();
    let window = {
        let current = current.clone();
        move |gtk_app: &gtk::Application| {
            let app = current.borrow_mut().get_or_insert_with(|| App::new(gtk_app)).clone();
            let fresh = !app.window.is_visible();
            app.window.present();
            (app, fresh)
        }
    };
    gtk_app.connect_startup(move |gtk_app| follow_theme(gtk_app, current.clone()));
    let activate = window.clone();
    gtk_app.connect_activate(move |gtk_app| {
        let (app, fresh) = activate(gtk_app);
        if fresh {
            app.show_home();
        }
    });
    gtk_app.connect_open(move |gtk_app, files, _| {
        if let Some(path) = files.first().and_then(|file| file.path()) {
            window(gtk_app).0.read(&path);
        }
    });
    gtk_app.run()
}
