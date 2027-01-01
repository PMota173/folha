use std::{cell::{Cell, RefCell}, collections::HashSet, hash::RandomState, path::{Path, PathBuf}, rc::Rc, time::{Duration, Instant}};

use gtk4::{self as gtk, gdk, gio, glib, prelude::*};

use crate::{
    confirm::{self, Confirm},
    lang::{self, follow, tr},
    article,
    assistant,
    dictionary::{self, Dictionary},
    card::Card,
    epub::{self, Epub},
    form::{Form, Subject},
    home::{Act, Facts, Home, Quote},
    library::{self, Entry, Order},
    log, markdown,
    notes::{self, Source},
    panel::{self, Panel, Row, foot, header, hint, label, leader},
    pen::{Canvas, Pattern},
    poster::{self, Poster},
    quotes::{Book, Quotes},
    reader::{Ask, Reader},
    report,
    options::{self, Control, Line, Options},
    settings::{self, Settings},
    shelf::cover_dots,
    state::{self, Highlight, State, Summary},
    stats::{self, Period},
    theme::{self, Theme},
    themes::Picker,
    time::Time,
    welcome::{self, Welcome},
};

/// The one window: home, library and reader take turns in it.
pub struct App {
    pub window: gtk::ApplicationWindow,
    stack: gtk::Stack,
    home: Rc<Home>,
    form: Form,
    time: Rc<Time>,
    period: Cell<Period>,
    poster: gtk::Box,
    picture: gtk::Picture,
    poster_hint: gtk::Label,
    list: gtk::ListBox,
    card: Rc<Card>,
    nothing: gtk::Label,
    search: gtk::Entry,
    problem: gtk::Label,
    /// What the screens show, to leave them alone when nothing changed.
    entries: RefCell<Vec<Entry>>,
    /// The rows of the library: the same entries, in the order the reader wants.
    listed: RefCell<Vec<Entry>>,
    order: Cell<Order>,
    /// How the books are shuffled.
    chance: RefCell<RandomState>,
    order_name: gtk::Label,
    library_hint: gtk::Label,
    reader: RefCell<Option<Rc<Reader>>>,
    settings: Cell<Settings>,
    sheet: Panel,
    themes: Rc<Picker>,
    welcome: Rc<Welcome>,
    /// A word about what just happened, on any screen.
    notice: gtk::Label,
    /// The settings as last seen in the file, which `folha config` changes too.
    known: RefCell<serde_json::Value>,
    watch: RefCell<Option<gio::FileMonitor>>,
    /// How many there were, for each to leave only at its own time.
    notices: Cell<usize>,
    /// Whether what is slow to draw is about to take the theme's colors.
    drying: Cell<bool>,
    /// A piece of a page as the settings make it.
    options: Rc<Options>,
    highlights: Panel,
    quotes: Rc<Quotes>,
    /// What the highlights panel shows.
    kept: RefCell<Vec<Kept>>,
    confirm: Rc<Confirm>,
    /// Whether the window may close and lose what was being written.
    leaving: Cell<bool>,
    prompt: gtk::Box,
    note: gtk::Entry,
    /// The note as it was before being changed.
    written: RefCell<String>,
    /// Book, chapter and offset of the highlight whose note is being written.
    noting: RefCell<Option<(String, usize, u64)>>,
    prompt_hint: gtk::Label,
    /// Whether the prompt is asking for an article's address.
    linking: Cell<bool>,
    downloading: Cell<bool>,
    /// The dictionary on its way, by its place in the list.
    fetching: Cell<Option<usize>>,
    /// The article just saved, to open with an empty address.
    saved: RefCell<Option<PathBuf>>,
    /// When the home and the library were last filled.
    filled: Cell<Option<Instant>>,
}

/// The shelf of articles has the same name on the disk in every language.
pub fn shelf_name(shelf: &str) -> &str {
    if article::is_shelf(shelf) { tr("Articles") } else { shelf }
}

pub const SAMPLE_TEXT: &str = "A book is a quiet room. You leave it in the middle of a sentence and, when you come back, the light is still on, the chair is where it was, and the next word is waiting for you as if no time had gone by at all.";

/// How long a quote rests before it comes back.
const REST: u64 = 3 * 24 * 60 * 60;

/// A highlight and the book it is from.
struct Kept {
    key: String,
    title: String,
    path: PathBuf,
    highlight: Highlight,
}


fn progress(percent: Option<f64>) -> String {
    match percent {
        None => tr("new").into(),
        // Few people read an index to its last page.
        Some(percent) if percent >= 99.0 => tr("read").into(),
        Some(percent) => format!("{percent:.0}%"),
    }
}

/// The address of a saved article. Some books have an address for identifier too.
fn article_address<'a>(path: &Path, key: &'a str) -> Option<&'a str> {
    let saved = path.parent().and_then(Path::file_name).and_then(|shelf| shelf.to_str()).is_some_and(article::is_shelf);
    key.split('|').next().filter(|address| saved && address.starts_with("http"))
}

/// How long each book is next to the others, and how much of it was read.
fn length(entry: &Entry) -> Canvas {
    let canvas = Canvas::new(180, 12);
    canvas.set_valign(gtk::Align::Center);
    let long = (entry.size as f32 / 3_000_000.0).min(1.0).powf(0.6).max(0.06);
    let read = entry.percent.unwrap_or(0.0) as f32 / 100.0;
    let broken = entry.error.is_some();
    canvas.set_draw(move |pen, width, height| {
        if !broken {
            let wide = width * long;
            let dot_fg = if pen.rich { pen.muted } else { pen.ink };
            pen.pattern_in(Pattern::Dots, 0.0, 0.0, wide, height, dot_fg, pen.paper);
            pen.fill(0.0, 0.0, wide * read, height, &pen.accent);
        }
    });
    canvas
}

fn quote_of_the_day(entries: &[Entry], state: &State) -> Option<Quote> {
    let now = state::now();
    let mut quotes: Vec<Quote> = vec![];
    for entry in entries.iter().filter(|e| e.error.is_none()) {
        let quote = |text: &str| Quote { text: text.split_whitespace().collect::<Vec<_>>().join(" "), title: entry.title.clone() };
        let highlights = state.highlights(&entry.key).into_iter().filter(|h| h.at + REST < now && !h.text.contains('\n'));
        quotes.extend(highlights.map(|h| quote(&h.text)));
        let summaries = state.summaries(&entry.key).into_iter().filter(|s| s.at + REST < now);
        quotes.extend(summaries.filter_map(|s| s.answers.first().map(|(_, answer)| quote(answer))));
    }
    // A step this big visits them all in an order that looks random, one a day.
    let today = (now / 86_400) as usize * 7919 % quotes.len().max(1);
    (!quotes.is_empty()).then(|| quotes.swap_remove(today))
}

fn scrolled(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder().child(child).build()
}

impl App {
    pub fn new(app: &gtk::Application) -> Rc<Self> {
        let vertical = |class: &str| {
            gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes([class]).build()
        };

        let settings = Settings::load(&state::file());
        panel::use_vim(settings.vim());
        lang::set(settings.language());
        let slot: Rc<RefCell<std::rc::Weak<App>>> = Rc::default();
        let app_of = slot.clone();
        let home = Home::new(move |act| {
            let Some(app) = app_of.borrow().upgrade() else { return };
            match act {
                Act::Read(path) => app.read(&path),
                Act::Library => app.show_library(),
                Act::Highlights => app.show_highlights(0),
                Act::Time => app.show_numbers(),
                Act::Article => app.ask_link(),
                Act::Settings => app.show_settings(0),
            }
        });
        let app_of = slot.clone();
        let time = Time::new(move |key| {
            app_of.borrow().upgrade().inspect(|app| app.show_book_numbers(key));
        });

        let shelves = vertical("screen");
        let search = gtk::Entry::new();
        follow(&search, |search| search.set_placeholder_text(Some(tr("search by title, author or shelf"))));
        let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).build();
        let nothing = gtk::Label::builder().xalign(0.0).valign(gtk::Align::Start).css_classes(["empty"]).build();
        follow(&nothing, |nothing| nothing.set_text(tr("No books found.")));
        let books = scrolled(&list);
        books.set_vexpand(true);
        let card = Card::new();
        let both = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        both.append(&books);
        both.append(&card.widget);
        books.set_hexpand(true);
        // Unseen: it only hears of the window's size, to give the card's room back to the list.
        let room = Canvas::new(-1, 0);
        let (weak, screen) = (Rc::downgrade(&card), shelves.downgrade());
        room.connect_resized(move |width, _| {
            let (weak, screen) = (weak.clone(), screen.clone());
            // Sizes can't change in the middle of handing them out.
            glib::idle_add_local_once(move || {
                weak.upgrade().zip(screen.upgrade()).inspect(|(card, screen)| card.fit(width, screen.height()));
            });
        });
        let (header, _, order_name) = header("Library");
        shelves.append(&header);
        shelves.append(&search);
        shelves.append(&room);
        shelves.append(&both);
        let library_hint = foot("status");
        shelves.append(&library_hint);

        let problem = gtk::Label::builder().wrap(true).css_classes(["empty"]).focusable(true).build();
        let stack = gtk::Stack::new();
        stack.add_named(&home.widget, Some("home"));
        stack.add_named(&shelves, Some("library"));
        stack.add_named(&problem, Some("problem"));
        let window = gtk::ApplicationWindow::builder()
            .application(app)
            .title("folha")
            .css_classes(["folha"])
            .default_width(1200)
            .default_height(860)
            .build();

        let sheet = Panel::sheet();
        let options = Options::new();
        let highlights = Panel::new();
        highlights.open_on_double_click();
        let quotes = Quotes::new(&highlights);
        let note = gtk::Entry::builder().hexpand(true).build();
        let prompt = vertical("sheet");
        prompt.set_valign(gtk::Align::End);
        prompt.set_visible(false);
        prompt.append(&note);
        let prompt_hint = foot("status");
        prompt.append(&prompt_hint);
        let layers = gtk::Overlay::builder().child(&stack).build();
        let form = Form::new();
        let app_of = slot.clone();
        let themes = Picker::new(move || {
            app_of.borrow().upgrade().inspect(|app| app.keep_theme());
        });
        let app_of = slot.clone();
        let welcome = Welcome::new(move |act| {
            app_of.borrow().upgrade().inspect(|app| app.welcomed(act));
        });
        let poster = vertical("panel");
        poster.set_visible(false);
        let picture = gtk::Picture::builder().vexpand(true).css_classes(["poster"]).build();
        let poster_hint = foot("status");
        poster.append(&picture);
        poster.append(&poster_hint);
        for layer in [&highlights.widget, &time.widget, &poster, &form.widget, &options.widget, &sheet.widget, &themes.widget, &welcome.widget, &prompt] {
            layers.add_overlay(layer);
        }
        let confirm = Confirm::new();
        layers.add_overlay(&confirm.widget);
        let notice = gtk::Label::builder()
            .css_classes(["notice"]).wrap(true).halign(gtk::Align::Center).valign(gtk::Align::End).can_target(false).visible(false).build();
        layers.add_overlay(&notice);
        window.set_child(Some(&layers));

        let this = Rc::new(App {
            window, stack, home, time, list, card, nothing, search, problem, sheet, themes, welcome, notice, options, highlights, quotes, prompt, note,
            form, poster, picture, poster_hint,
            period: Cell::new(Period::this_month()),
            settings: Cell::new(settings),
            kept: RefCell::default(),
            confirm,
            leaving: Cell::new(false),
            drying: Cell::new(false),
            notices: Cell::new(0),
            known: RefCell::new(state::load(&state::file()).unwrap_or_default().settings().clone()),
            watch: RefCell::default(),
            written: RefCell::default(),
            noting: RefCell::default(),
            prompt_hint,
            linking: Cell::new(false),
            downloading: Cell::new(false),
            fetching: Cell::default(),
            saved: RefCell::default(),
            filled: Cell::default(),
            entries: RefCell::default(),
            listed: RefCell::default(),
            order: Cell::new(Order::Title),
            chance: RefCell::default(),
            order_name,
            library_hint,
            reader: RefCell::default(),
        });
        slot.replace(Rc::downgrade(&this));
        // What the clicked keys do, from any screen.
        let press = gio::SimpleAction::new("press", Some(glib::VariantTy::STRING));
        let weak = Rc::downgrade(&this);
        press.connect_activate(move |_, name| {
            weak.upgrade().zip(name.and_then(|name| name.str())).inspect(|(app, name)| app.press(name));
        });
        this.window.add_action(&press);
        this.connect();
        this
    }

    fn connect(self: &Rc<Self>) {
        let weak = Rc::downgrade(self);
        self.list.connect_row_activated(move |_, row| {
            let Some(app) = weak.upgrade() else { return };
            let path = app.listed.borrow().get(row.index() as usize).map(|e| e.path.clone());
            path.inspect(|path| app.read(path));
        });
        let weak = Rc::downgrade(self);
        self.list.set_filter_func(move |row| {
            let Some(app) = weak.upgrade() else { return true };
            let wanted = library::plain(&app.search.text());
            app.listed.borrow().get(row.index() as usize).is_some_and(|e| {
                let text = library::plain(&format!("{} {} {}", e.title, e.author, shelf_name(&e.shelf)));
                wanted.split_whitespace().all(|word| text.contains(word))
            })
        });
        let weak = Rc::downgrade(self);
        self.list.set_header_func(move |row, before| {
            let Some(app) = weak.upgrade() else { return };
            if app.order.get() != Order::Title {
                return row.set_header(gtk::Widget::NONE);
            }
            let entries = app.listed.borrow();
            let shelf = |row: &gtk::ListBoxRow| entries.get(row.index() as usize).map(|e| e.shelf.clone());
            let name = shelf(row).filter(|_| before.is_none_or(|before| shelf(before) != shelf(row)));
            let header = name.map(|name| if name.is_empty() { label(&library::tilde(&library::folder()), "shelf") } else { label(shelf_name(&name), "shelf") });
            row.set_header(header.as_ref());
        });
        let weak = Rc::downgrade(self);
        self.search.connect_changed(move |_| {
            let Some(app) = weak.upgrade() else { return };
            app.list.invalidate_filter();
            // While typing, the one that enter would go to.
            let found = app.first_match();
            app.card.widget.set_opacity(if found.is_some() { 1.0 } else { 0.0 });
            found.inspect(|row| app.show_card(row));
        });
        let weak = Rc::downgrade(self);
        self.search.connect_activate(move |_| {
            weak.upgrade().inspect(|app| app.focus_first_match());
        });

        let weak = Rc::downgrade(self);
        self.highlights.connect_chosen(move |row| {
            weak.upgrade().inspect(|app| app.open_highlight(row));
        });
        let weak = Rc::downgrade(self);
        self.sheet.connect_chosen(move |row| {
            weak.upgrade().inspect(|app| app.pick_dictionary(row));
        });
        let weak = Rc::downgrade(self);
        self.options.connect_opened(move |row| {
            // A click beside the options only takes the row.
            weak.upgrade().filter(|_| row == 0 || settings::opens(row)).inspect(|app| app.open_setting(row));
        });
        let weak = Rc::downgrade(self);
        self.note.connect_activate(move |note| {
            let Some(app) = weak.upgrade() else { return };
            if app.linking.get() {
                app.save_article(&note.text());
            } else {
                let (new, old) = (note.text(), app.written.borrow().clone());
                if !new.trim().is_empty() || old.trim().is_empty() {
                    return app.save_note(&new);
                }
                let weak = weak.clone();
                app.confirm.ask(tr("Delete this note?"), &old, tr("The highlight stays."), [tr("cancel"), tr("delete")], move || {
                    weak.upgrade().inspect(|app| app.save_note(""));
                });
            }
        });

        // Books dropped in the folder show up when the window gets the focus back.
        let weak = Rc::downgrade(self);
        self.window.connect_is_active_notify(move |window| {
            let Some(app) = weak.upgrade() else { return };
            match &*app.reader.borrow() {
                Some(reader) => reader.run_clock(),
                // The first focus comes right after the home was filled.
                None if window.is_active() && app.filled.get().is_none_or(|at| at.elapsed() > Duration::from_secs(1)) => app.refresh(),
                None => {}
            }
        });
        let weak = Rc::downgrade(self);
        self.stack.connect_can_focus_notify(move |_| {
            weak.upgrade().inspect(|app| app.reader.borrow().iter().for_each(|reader| reader.run_clock()));
        });
        let weak = Rc::downgrade(self);
        self.window.connect_close_request(move |_| {
            let Some(app) = weak.upgrade() else { return glib::Propagation::Proceed };
            if let Some(text) = app.unsaved().filter(|_| !app.leaving.get()) {
                if !app.confirm.is_open() {
                    let weak = weak.clone();
                    confirm::discard(&app.confirm, &text, move || {
                        weak.upgrade().inspect(|app| {
                            app.leaving.set(true);
                            app.window.close();
                        });
                    });
                }
                return glib::Propagation::Stop;
            }
            app.reader.borrow().iter().for_each(|reader| reader.close_visit());
            glib::Propagation::Proceed
        });

        let watch = gio::File::for_path(state::file()).monitor_file(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE);
        if let Ok(watch) = &watch {
            let weak = Rc::downgrade(self);
            watch.connect_changed(move |_, _, _, _| {
                weak.upgrade().inspect(|app| app.settings_changed());
            });
        }
        // It stops when dropped.
        self.watch.replace(watch.ok());

        let drop = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
        // Before the web view here too.
        drop.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        drop.connect_enter(move |_, _, _| {
            weak.upgrade().inspect(|app| app.say(&t!("drop it to copy it to {}", library::tilde(&library::folder()))));
            gdk::DragAction::COPY
        });
        let weak = Rc::downgrade(self);
        drop.connect_leave(move |_| {
            weak.upgrade().inspect(|app| app.notice.set_visible(false));
        });
        let weak = Rc::downgrade(self);
        drop.connect_drop(move |_, files, _, _| {
            let files = files.get::<gdk::FileList>().map(|files| files.files()).unwrap_or_default();
            let files = files.iter().filter_map(|file| file.path()).collect();
            weak.upgrade().inspect(|app| app.receive_books(files)).is_some()
        });
        self.window.add_controller(drop);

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

    /// A key clicked at the foot of a screen, or an option of the settings, like `set 3 1`.
    fn press(self: &Rc<Self>, name: &str) {
        if let Some(option) = name.strip_prefix("set ") {
            if let Some((row, option)) = option.split_once(' ').and_then(|(row, option)| Some((row.parse().ok()?, option.parse().ok()?))) {
                self.set_option(row, option);
            }
            return;
        }
        if let Some((_, rows)) = name.strip_prefix("group ").and_then(|group| settings::GROUPS.get(group.parse::<usize>().ok()?)) {
            return self.show_settings(rows[0]);
        }
        use gdk::Key;
        let Some(key) = panel::key_named(name) else { return };
        let focus = gtk::prelude::GtkWindowExt::focus(&self.window);
        let text = focus.and_downcast::<gtk::Text>();
        if text.is_some() && key.to_unicode().is_some_and(|letter| !letter.is_control()) {
            // It would be typed.
            gtk::prelude::GtkWindowExt::set_focus(&self.window, gtk::Widget::NONE);
        }
        let shift = if name.starts_with("shift ") { gdk::ModifierType::SHIFT_MASK } else { gdk::ModifierType::empty() };
        if self.key(key, shift) {
            return;
        }
        // What GTK does by itself with the ones that aren't ours.
        if key == Key::Return {
            match (text, gtk::prelude::GtkWindowExt::focus(&self.window)) {
                (Some(text), _) => text.emit_activate(),
                (_, focus) => _ = focus.inspect(|focus| _ = focus.activate()),
            }
        }
        self.move_focus(key);
    }

    fn move_focus(&self, arrow: gdk::Key) {
        use gdk::Key;
        let direction = match arrow {
            Key::Down => gtk::DirectionType::Down,
            Key::Up => gtk::DirectionType::Up,
            Key::Left => gtk::DirectionType::Left,
            Key::Right => gtk::DirectionType::Right,
            _ => return,
        };
        self.window.child_focus(direction);
    }

    /// Goes straight to an option of the settings.
    fn set_option(self: &Rc<Self>, row: usize, option: usize) {
        let now = match row {
            0 => theme::chosen(),
            settings::ASSISTANT => assistant::found().iter().position(|tool| Some(*tool) == assistant::chosen()).unwrap_or(0),
            _ if settings::opens(row) => return,
            _ => self.settings.get().chosen(row),
        };
        self.nudge(row, option as isize - now as isize);
    }

    /// Changes a row of the settings to an option some steps away.
    fn nudge(self: &Rc<Self>, row: usize, step: isize) {
        match row {
            0 => self.change_theme(step),
            settings::ASSISTANT => {
                if let Err(e) = assistant::change(step) {
                    self.say(&t!("I couldn't save it: {}", e));
                }
            }
            _ if settings::opens(row) => return,
            _ => self.change_setting(row - 1, step),
        }
        self.show_settings(row);
    }

    /// Whether the key was ours.
    fn key(self: &Rc<Self>, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
        use gdk::ModifierType as Mod;
        let typing = gtk::prelude::GtkWindowExt::focus(&self.window).is_some_and(|focus| focus.is::<gtk::Text>() || focus.is::<gtk::TextView>());
        let plain = !modifiers.intersects(Mod::CONTROL_MASK | Mod::ALT_MASK | Mod::SUPER_MASK);
        let Some((arrow, shift)) = panel::arrow(key).filter(|_| plain && !typing) else { return self.act(key, modifiers) };
        if !self.act(arrow, if shift { Mod::SHIFT_MASK } else { Mod::empty() }) {
            self.move_focus(arrow);
        }
        true
    }

    fn act(self: &Rc<Self>, key: gdk::Key, modifiers: gdk::ModifierType) -> bool {
        use gdk::{Key, ModifierType as Mod};
        if modifiers.intersects(Mod::CONTROL_MASK | Mod::ALT_MASK | Mod::SUPER_MASK) {
            return false;
        }
        // A new line in a summary.
        if self.form.is_open() && !self.confirm.is_open() && modifiers.contains(Mod::SHIFT_MASK) && matches!(key, Key::Return | Key::KP_Enter) {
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
        if in_library && matches!(key, Key::Tab | Key::ISO_Left_Tab) {
            self.order.set(self.order.get().moved(if key == Key::Tab { 1 } else { -1 }));
            self.fill_library();
            self.focus_first_match();
            return true;
        }
        if in_library && self.search.focus_child().is_some() {
            match key {
                Key::Escape => {
                    self.search.set_text("");
                    self.focus_first_match();
                    // Without books there is nowhere else to go.
                    if self.first_match().is_none() {
                        self.show_home();
                    }
                }
                Key::Down => self.focus_first_match(),
                _ => return false,
            }
            return true;
        }
        match key {
            Key::q => {
                self.window.close();
                return true;
            }
            Key::a => {
                self.show_settings(0);
                return true;
            }
            Key::d => {
                self.show_highlights(0);
                return true;
            }
            Key::s => {
                self.show_numbers();
                return true;
            }
            Key::plus | Key::equal | Key::KP_Add => {
                self.change_setting(settings::SIZE, 1);
                return true;
            }
            Key::minus | Key::KP_Subtract => {
                self.change_setting(settings::SIZE, -1);
                return true;
            }
            Key::z if self.reader.borrow().is_some() => {
                let step = if self.settings.get().hides_footer() { -1 } else { 1 };
                self.change_setting(settings::FOOTER, step);
                return true;
            }
            Key::Escape if screen.as_deref() != Some("home") => {
                self.show_home();
                return true;
            }
            _ => {}
        }
        if self.reader.borrow().is_some() {
            return false;
        }
        if screen.as_deref() == Some("home") && self.home.key(key) {
            return true;
        }
        match key {
            Key::r if in_library && self.order.get() == Order::Shuffled => {
                self.chance.take();
                self.fill_library();
                self.focus_first_match();
                true
            }
            Key::n => {
                self.ask_link();
                true
            }
            Key::slash => {
                if !in_library {
                    self.show_library();
                }
                self.search.grab_focus()
            }
            _ => return false,
        };
        true
    }

    fn say(self: &Rc<Self>, text: &str) {
        self.notice.set_text(text);
        self.notice.set_visible(true);
        let mine = self.notices.get() + 1;
        self.notices.set(mine);
        let weak = Rc::downgrade(self);
        glib::timeout_add_local_once(std::time::Duration::from_secs(5), move || {
            weak.upgrade().filter(|app| app.notices.get() == mine).inspect(|app| app.notice.set_visible(false));
        });
    }

    /// Books dropped on the window. Some file managers don't lend them to a Flatpak, that sees only a few folders: the
    /// dialog does.
    fn receive_books(self: &Rc<Self>, files: Vec<PathBuf>) {
        let (hidden, files): (Vec<_>, Vec<_>) = files.into_iter().partition(|file| state::in_flatpak() && !file.exists());
        if !files.is_empty() {
            self.add_books(files);
        }
        let Some(folder) = hidden.first().and_then(|file| file.parent()) else { return };
        let filter = gtk::FileFilter::new();
        filter.set_name(Some("EPUB"));
        filter.add_suffix("epub");
        let dialog = gtk::FileDialog::builder().title(tr("Choose the books to add")).modal(true).default_filter(&filter).build();
        dialog.set_initial_folder(Some(&gio::File::for_path(folder)));
        self.say(tr("Flatpak hides that folder from folha. Choose the books in the window that opens."));
        let app = self.clone();
        dialog.open_multiple(Some(&self.window), gio::Cancellable::NONE, move |chosen| match chosen {
            Ok(chosen) => app.add_books(chosen.iter::<gio::File>().flatten().filter_map(|file| file.path()).collect()),
            Err(e) if e.matches(gtk::DialogError::Dismissed) => {}
            Err(e) => app.say(&t!("I couldn't open the file: {}", e.message())),
        });
    }

    /// Copies books to the folder and takes the last one in hand.
    fn add_books(self: &Rc<Self>, files: Vec<PathBuf>) {
        let (app, known) = (self.clone(), self.entries.borrow().clone());
        glib::spawn_future_local(async move {
            let add = move || {
                let root = library::folder();
                files.iter().map(|file| {
                    let name = file.file_name().unwrap_or_default().to_string_lossy();
                    library::add(&root, file, &known).map_err(|e| format!("{name}: {e}"))
                }).collect::<Vec<_>>()
            };
            let Ok(done) = gio::spawn_blocking(add).await else { return };
            let new = done.iter().flatten().filter(|(_, _, new)| *new).count();
            let problems: Vec<_> = done.iter().filter_map(|done| done.as_ref().err().cloned()).collect();
            let first = match done.iter().flatten().next_back() {
                _ if new > 1 => t!("{} books added", new),
                Some((title, _, _)) if new == 1 => t!("{} is on the shelf", title),
                Some((title, _, _)) => t!("{} was already on the shelf", title),
                None => String::new(),
            };
            app.say(&std::iter::once(first).filter(|first| !first.is_empty()).chain(problems).collect::<Vec<_>>().join("\n"));
            if app.reader.borrow().is_none() {
                app.refresh();
                if let Some((_, path, _)) = done.iter().flatten().next_back().filter(|_| app.stack.can_focus()) {
                    app.home.hold(path);
                }
            }
        });
    }

    /// The settings that aren't a choice between a few options.
    fn open_setting(self: &Rc<Self>, row: usize) {
        match row {
            0 => self.themes.show(self.home.sample()),
            settings::BOOKS => self.choose_folder(tr("Books folder"), "books", library::folder(), |app| {
                app.redraw(true);
                app.show_settings(settings::BOOKS);
            }),
            settings::NOTES => {
                let start = notes::folder().unwrap_or_else(glib::home_dir);
                self.choose_folder(tr("Notes folder"), "notes", start, |app| app.show_settings(settings::NOTES));
            }
            settings::DICTIONARIES => self.show_dictionaries(0),
            settings::WELCOME => {
                self.options.widget.set_visible(false);
                self.show_welcome();
            }
            settings::SET_UP => {
                if let Err(e) = assistant::set_up() {
                    self.say(&e);
                }
            }
            settings::AI_LANGUAGE => {
                self.options.widget.set_visible(false);
                self.form.show_language(&settings::ai_language().unwrap_or_default());
            }
            _ => {
                self.options.widget.set_visible(false);
                self.form.show_questions(&state::load(&state::file()).unwrap_or_default().questions());
            }
        }
    }

    fn show_dictionaries(self: &Rc<Self>, selected: usize) {
        let chosen = dictionary::chosen().map(|dictionary| dictionary.code);
        let row = |(i, dictionary): (usize, &Dictionary)| {
            let name = settings::language_name(dictionary.code);
            let name = if chosen == Some(dictionary.code) { format!("[{name}]") } else { format!(" {name} ") };
            let size = t!("{} MB · {} thousand words", format!("{:.1}", dictionary.bytes as f64 / 1e6), dictionary.words / 1000);
            let now = match self.fetching.get() {
                Some(other) if other == i => t!("downloading, {}%", dictionary.progress()),
                _ if dictionary.is_here() => tr("on this computer").into(),
                _ => size,
            };
            Row { text: format!("<b>{name:<14}</b> {now}"), ..Row::default() }
        };
        let rows = dictionary::ALL.iter().enumerate().map(row).collect();
        self.sheet.show(tr("Dictionaries from English"), "", tr("enter downloads or uses · x removes · esc back"), rows, selected);
    }

    /// Uses a dictionary, downloading it first if it isn't here.
    fn pick_dictionary(self: &Rc<Self>, row: usize) {
        let Some(dictionary) = dictionary::ALL.get(row) else { return };
        if dictionary.is_here() {
            return self.use_dictionary(row);
        }
        if self.fetching.get().is_some() {
            return self.say(tr("still downloading the last one…"));
        }
        self.fetching.set(Some(row));
        self.show_dictionaries(row);
        let app = self.clone();
        glib::spawn_future_local(async move {
            let done = dictionary.download().await;
            app.fetching.set(None);
            match done {
                Ok(()) => app.use_dictionary(row),
                Err(e) => app.say(&e),
            }
            app.show_dictionaries_again();
        });
        let weak = Rc::downgrade(self);
        glib::timeout_add_local(std::time::Duration::from_millis(300), move || {
            let Some(app) = weak.upgrade().filter(|app| app.fetching.get().is_some()) else { return glib::ControlFlow::Break };
            app.show_dictionaries_again();
            glib::ControlFlow::Continue
        });
    }

    fn use_dictionary(self: &Rc<Self>, row: usize) {
        if let Err(e) = settings::translate_to(dictionary::ALL[row].code) {
            self.say(&t!("I couldn't save it: {}", e));
        }
        self.settings.set(Settings::load(&state::file()));
        self.show_dictionaries_again();
    }

    /// Follows a download, if they are still in sight.
    fn show_dictionaries_again(self: &Rc<Self>) {
        if self.sheet.is_open() {
            self.show_dictionaries(self.sheet.selected().unwrap_or(0));
        }
    }

    /// Saves what was written for the settings.
    fn save_asked(self: &Rc<Self>, subject: Subject) {
        let one_line = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut texts: Vec<_> = self.form.texts().iter().map(|(_, text)| one_line(text)).collect();
        let saved = match subject {
            Subject::Language => state::save_setting(&state::file(), "ai_language", texts.pop().unwrap_or_default()),
            _ => state::save_setting(&state::file(), "questions", texts),
        };
        if let Err(e) = saved {
            return self.say(&t!("I couldn't save it: {}", e));
        }
        self.close_layer();
    }

    /// Lets a folder be chosen and saves it under `name`.
    fn choose_folder(self: &Rc<Self>, title: &str, name: &'static str, start: PathBuf, then: impl FnOnce(&Rc<Self>) + 'static) {
        let dialog = gtk::FileDialog::builder().title(title).modal(true).build();
        dialog.set_initial_folder(Some(&gio::File::for_path(start)));
        let app = self.clone();
        dialog.select_folder(Some(&self.window), gio::Cancellable::NONE, move |chosen| {
            // Closing it without choosing is an error too.
            let Some(folder) = chosen.ok().and_then(|folder| folder.path()) else { return };
            let saved = folder.to_str().ok_or_else(|| std::io::Error::other("UTF-8")).and_then(|folder| state::save_setting(&state::file(), name, folder));
            if let Err(e) = saved {
                return app.say(&t!("I couldn't save it: {}", e));
            }
            then(&app);
        });
    }

    /// Reads the folder again and redraws the screens if something changed.
    pub fn refresh(self: &Rc<Self>) {
        self.redraw(false);
    }

    /// Draws everything again if `again`, even if nothing changed.
    fn redraw(self: &Rc<Self>, again: bool) {
        let state = state::load(&state::file()).unwrap_or_default();
        let entries = library::scan(&library::folder(), &state);
        self.welcome.set_books(entries.iter().filter(|entry| entry.error.is_none()).count(), library::tilde(&library::folder()));
        // With no books, the first time is already the same as nothing, and the screen still has to be filled.
        let same = !again && *self.entries.borrow() == entries && !self.library_hint.text().is_empty();
        let quote = quote_of_the_day(&entries, &state);
        let theme = [(tr("Theme"), tr(theme::NAMES[theme::chosen()]))];
        let settings: Vec<_> = theme.into_iter().chain(self.settings.get().rows()).map(|(name, value)| format!("{} {value}", name.to_lowercase())).collect();
        self.home.fill(Facts {
            is_article: entries.iter().map(|e| article_address(&e.path, &e.key).is_some()).collect(),
            entries: entries.clone(), quote, state,
            readings: stats::load(&log::file()),
            settings: settings.join(" · "),
        }, again);
        self.filled.set(Some(Instant::now()));
        let at_home = self.stack.visible_child_name().as_deref() == Some("home") && self.stack.can_focus();
        if at_home {
            self.home.focus();
        }
        if same {
            return;
        }
        self.entries.replace(entries);

        // The row in use is about to go, and the focus with it.
        let focused = self.list.focus_child().and_downcast::<gtk::ListBoxRow>().map(|row| row.index());
        self.fill_library();
        if let Some(focused) = focused {
            let last = self.entries.borrow().len() as i32 - 1;
            self.list.row_at_index(focused.min(last)).inspect(|row| {
                row.grab_focus();
            });
        }
    }

    /// Lists the books in the chosen order.
    fn fill_library(self: &Rc<Self>) {
        let order = self.order.get();
        self.order_name.set_text(order.name());
        // The shelves' names bring their own.
        self.list.set_margin_top(if order == Order::Title { 0 } else { 12 });
        self.library_hint.set_markup(&panel::hint(if order == Order::Shuffled {
            tr("enter opens · tab order · r shuffles again · / search · n article · esc back · q quits")
        } else {
            tr("enter opens · tab order · / search · n article · esc back · q quits")
        }));
        self.list.remove_all();
        self.listed.replace(library::ordered(&self.entries.borrow(), order, &self.chance.borrow()));
        // GTK removes the placeholder along with the rows.
        self.list.set_placeholder(Some(&self.nothing));
        for entry in &*self.listed.borrow() {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 24);
            let text = label("", "text");
            let [title, author] = [&entry.title, entry.error.as_ref().unwrap_or(&entry.author)].map(|text| glib::markup_escape_text(text));
            text.set_markup(&format!("<b>{title}</b>  <span alpha='75%'>{author}</span>"));
            row.append(&text);
            row.append(&leader());
            row.append(&length(entry));
            let read = if entry.error.is_some() { tr("error").into() } else { progress(entry.percent) };
            let read = gtk::Label::builder().label(read).width_chars(5).xalign(1.0).build();
            row.append(&read);
            let row = gtk::ListBoxRow::builder().child(&row).css_classes(["led"]).build();
            let weak = Rc::downgrade(self);
            row.connect_has_focus_notify(move |row| {
                weak.upgrade().filter(|_| row.has_focus()).inspect(|app| app.show_card(row));
            });
            self.list.append(&row);
        }
    }

    fn show(&self, screen: &str, title: &str) {
        self.stack.set_visible_child_name(screen);
        self.window.set_title(Some(title));
    }

    pub fn show_home(self: &Rc<Self>) {
        self.show("home", "folha");
        // The book just closed is the one in hand now.
        if self.close_book() {
            self.home.reset();
        }
        self.refresh();
        self.home.focus();
    }

    fn show_library(self: &Rc<Self>) {
        self.search.set_text("");
        self.show("library", tr("library · folha"));
        self.focus_first_match();
    }

    fn first_match(&self) -> Option<gtk::ListBoxRow> {
        (0..).map_while(|i| self.list.row_at_index(i)).find(|row| row.is_child_visible())
    }

    fn focus_first_match(&self) {
        self.first_match().inspect(|row| {
            row.grab_focus();
        });
    }

    fn show_card(&self, row: &gtk::ListBoxRow) {
        if let Some(entry) = self.listed.borrow().get(row.index() as usize) {
            let (blocks, done) = self.home.about_book(entry);
            self.card.show(entry, blocks, &done);
        }
    }

    /// Whether there was one open.
    fn close_book(&self) -> bool {
        let reader = self.reader.take();
        if let Some(reader) = &reader {
            reader.close_visit();
            self.stack.remove(&reader.widget);
        }
        reader.is_some()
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
                (Ask::Home, _) => app.show_home(),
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
                self.problem.set_label(&format!("{}\n\n{e}\n\n{}", path.display(), tr("esc back")));
                self.show("problem", "folha");
                self.problem.grab_focus();
            }
        }
    }

    /// The panels over everything: note, settings and highlights. Like `Reader::key`.
    fn layer_key(self: &Rc<Self>, key: gdk::Key) -> Option<bool> {
        use gdk::Key;
        if self.confirm.is_open() {
            self.confirm.key(key);
            return Some(true);
        }
        if self.welcome.is_open() {
            return self.welcome.key(key).then_some(true);
        }
        let open = self.prompt.is_visible() || self.form.is_open() || self.themes.is_open() || self.sheet.is_open() || self.options.is_open() || self.poster.is_visible()
            || self.time.is_open() || self.highlights.is_open();
        if open && key == Key::Escape {
            match self.unsaved() {
                Some(text) => {
                    let app = self.clone();
                    confirm::discard(&self.confirm, &text, move || app.close_layer());
                }
                None => self.close_layer(),
            }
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
                match self.form.subject() {
                    Subject::Summary => self.save_summary(),
                    subject => self.save_asked(subject),
                }
            }
            return Some(true);
        }
        if self.poster.is_visible() {
            match key {
                Key::Left => self.show_poster(self.period.get().moved(-1)),
                Key::Right => self.show_poster(self.period.get().moved(1)),
                Key::m => self.show_poster(Period::this_month()),
                Key::a => self.show_poster(self.period.get().year()),
                Key::g => self.keep_poster(),
                Key::q => return None,
                _ => {}
            }
            return Some(true);
        }
        if self.time.is_open() {
            let period = self.period.get();
            let period = match key {
                Key::q => return None,
                Key::Down => {
                    self.time.step(1);
                    return Some(true);
                }
                Key::Up => {
                    self.time.step(-1);
                    return Some(true);
                }
                _ if self.time.is_of_book() => return Some(true),
                Key::Left => period.moved(-1),
                Key::Right => period.moved(1),
                Key::m => Period::this_month(),
                Key::a => period.year(),
                Key::t => Period::Always,
                Key::r => {
                    self.show_poster(if period == Period::Always { period.year() } else { period });
                    return Some(true);
                }
                Key::Return | Key::KP_Enter => {
                    let key = self.time.chosen();
                    key.inspect(|key| self.show_book_numbers(key));
                    return Some(true);
                }
                _ => return Some(true),
            };
            self.period.set(period);
            self.time.show(period);
            return Some(true);
        }
        if self.themes.is_open() {
            match key {
                Key::Left => self.themes.step(-1),
                Key::Right => self.themes.step(1),
                Key::Return | Key::KP_Enter => self.keep_theme(),
                Key::q => return None,
                _ => {}
            }
            return Some(true);
        }
        if self.sheet.is_open() {
            let choice = self.sheet.selected().unwrap_or(0);
            let Some(dictionary) = dictionary::ALL.get(choice).filter(|dictionary| key == Key::x && dictionary.is_here()) else {
                return self.sheet.key(key);
            };
            // Without asking: enter brings it back.
            if let Err(e) = dictionary.remove() {
                self.say(&t!("I couldn't remove it: {}", e));
            }
            self.show_dictionaries(choice);
            return Some(true);
        }
        if self.options.is_open() {
            let row = self.options.chosen();
            match key {
                Key::Down => _ = self.options.step(1).inspect(|row| self.show_settings(*row)),
                Key::Up => _ = self.options.step(-1).inspect(|row| self.show_settings(*row)),
                Key::Tab => self.show_settings(self.options.next_group(1)),
                Key::ISO_Left_Tab => self.show_settings(self.options.next_group(settings::GROUPS.len() - 1)),
                Key::Left | Key::minus => self.nudge(row, -1),
                Key::Right | Key::plus | Key::equal => self.nudge(row, 1),
                Key::Return | Key::KP_Enter if row == 0 || settings::opens(row) => self.open_setting(row),
                Key::a => self.close_layer(),
                Key::q => return None,
                _ => {}
            }
            return Some(true);
        }
        if self.highlights.is_open() {
            let row = self.highlights.selected();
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
            None if self.stack.visible_child_name().as_deref() == Some("home") => self.home.focus(),
            None => self.focus_first_match(),
        }
    }

    /// What was written in the panel on top and closing it would lose.
    fn unsaved(&self) -> Option<String> {
        let text = if self.prompt.is_visible() {
            let text = self.note.text().to_string();
            (!self.linking.get() && text != *self.written.borrow()).then_some(text)
        } else {
            self.form.is_open().then(|| self.form.unsaved()).flatten()
        };
        text.filter(|text| !text.trim().is_empty())
    }

    /// Closes the panel on top.
    fn close_layer(self: &Rc<Self>) {
        if self.prompt.is_visible() {
            self.prompt.set_visible(false);
            self.noting.take();
            self.linking.set(false);
            self.highlights.widget.set_can_focus(true);
            if self.highlights.is_open() {
                // On the same passage: the next key may delete it.
                return self.highlights.select(self.quotes.chosen());
            }
        } else if self.form.is_open() {
            self.form.widget.set_visible(false);
            match self.form.subject() {
                Subject::Summary => {}
                Subject::Questions => return self.show_settings(settings::QUESTIONS),
                Subject::Language => return self.show_settings(settings::AI_LANGUAGE),
            }
            self.cover_up(false);
            // Only after the last page: with `r` the reader is in the middle of the chapter.
            let reader = self.reader.borrow().clone();
            return reader.iter().for_each(|reader| reader.answered());
        } else if self.themes.is_open() {
            self.themes.give_up();
            self.themes.widget.set_visible(false);
            return self.show_settings(0);
        } else if self.sheet.is_open() {
            self.sheet.widget.set_visible(false);
            return self.show_settings(settings::DICTIONARIES);
        } else if self.options.is_open() {
            self.options.widget.set_visible(false);
        } else if self.poster.is_visible() {
            self.poster.set_visible(false);
            return self.time.show(self.period.get());
        } else if self.time.is_open() {
            // From a book back to all of them, unless it is the open one.
            if self.time.is_of_book() && self.reader.borrow().is_none() {
                return self.time.show(self.period.get());
            }
            self.time.widget.set_visible(false);
        } else {
            self.highlights.widget.set_visible(false);
        }
        self.cover_up(false);
    }

    fn show_settings(self: &Rc<Self>, row: usize) {
        let mut lines = vec![Line { id: 0, name: tr("Theme"), control: Control::Themes }];
        lines.extend((1..).zip(self.settings.get().choices()).map(|(id, (name, options, chosen))| {
            let control = if [settings::SIZE_ROW, settings::LEADING_ROW].contains(&id) { Control::Steps(options, chosen) } else { Control::Options(options, chosen) };
            Line { id, name, control }
        }));
        let mut opens = |id, name, now: String| lines.push(Line { id, name, control: Control::Opens(now) });
        let questions = state::load(&state::file()).unwrap_or_default().questions();
        let here: Vec<_> = dictionary::ALL.iter().filter(|dictionary| dictionary.is_here()).map(|dictionary| settings::language_name(dictionary.code)).collect();
        opens(settings::BOOKS, tr("Books folder"), library::tilde(&library::folder()));
        opens(settings::NOTES, tr("Notes folder"), notes::folder().map_or_else(|| tr("not chosen yet").into(), |folder| library::tilde(&folder)));
        opens(settings::DICTIONARIES, tr("Dictionaries"), if here.is_empty() { tr("none yet").into() } else { here.join(" · ") });
        opens(settings::QUESTIONS, tr("Questions"), if questions.is_empty() { tr("none, one free field").into() } else { questions.join(" · ") });
        opens(settings::WELCOME, tr("First steps"), tr("see them again").into());
        match assistant::chosen() {
            Some(tool) => {
                opens(settings::SET_UP, tr("Set up"), t!("with {}", assistant::TOOLS[tool].1));
                opens(settings::AI_LANGUAGE, tr("AI language"), settings::ai_language().unwrap_or_else(|| tr("the app's").into()));
                let found = assistant::found();
                let names = found.iter().map(|tool| assistant::TOOLS[*tool].1).collect();
                let chosen = found.iter().position(|other| *other == tool).unwrap_or(0);
                lines.push(Line { id: settings::ASSISTANT, name: tr("AI"), control: Control::Options(names, chosen) });
            }
            None if state::in_flatpak() => opens(settings::ASSISTANT, tr("AI"), tr("not in the Flatpak version").into()),
            None => opens(settings::ASSISTANT, tr("AI"), tr("install Claude Code, Codex or OpenCode to use this").into()),
        }
        self.cover_up(true);
        let facts = options::Facts {
            settings: Some(self.settings.get()),
            page: self.reader.borrow().as_ref().map(|reader| reader.page_text()),
            books: self.entries.borrow().iter().filter(|entry| entry.error.is_none()).count(),
            folder: library::tilde(&library::folder()),
            questions,
        };
        self.options.show(lines, facts, row);
    }

    pub fn show_welcome(self: &Rc<Self>) {
        self.cover_up(true);
        self.welcome.show(assistant::chosen().map(|tool| assistant::TOOLS[tool].1));
    }

    fn welcomed(self: &Rc<Self>, act: welcome::Act) {
        use welcome::Act;
        match act {
            Act::Theme(i) => self.change_theme(i as isize - theme::chosen() as isize),
            Act::Folder => self.choose_folder(tr("Books folder"), "books", library::folder(), |app| app.redraw(true)),
            Act::Assistant => {
                if let Err(e) = assistant::set_up() {
                    self.say(&e);
                }
            }
            Act::Classic => {
                self.welcome.set_loading(true);
                let app = self.clone();
                glib::spawn_future_local(async move {
                    let done = library::download_free_book().await;
                    app.welcome.set_loading(false);
                    match done {
                        Ok((title, _)) => app.say(&t!("{} is on the shelf", title)),
                        Err(e) => app.say(&e),
                    }
                    app.refresh();
                });
            }
            Act::Done => {
                // Any setting will do: with the file there, the next time isn't the first.
                if let Err(e) = state::save_setting(&state::file(), "welcomed", true) {
                    self.say(&t!("I couldn't save it: {}", e));
                }
                self.welcome.widget.set_visible(false);
                self.cover_up(false);
                self.home.arrive();
            }
        }
    }

    fn change_theme(self: &Rc<Self>, step: isize) {
        let before = theme::chosen();
        theme::choose(before.saturating_add_signed(step).min(theme::NAMES.len() - 1));
        theme::paint();
        self.dress();
        if let Err(e) = theme::keep(before) {
            eprintln!("folha: couldn't save the theme: {e}");
        }
        // Covers take a while: once, after the last step.
        if !self.drying.replace(true) {
            let app = self.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
                app.drying.set(false);
                app.theme_changed();
            });
        }
    }

    /// The theme in hand on their shelf is the one from now on.
    fn keep_theme(self: &Rc<Self>) {
        if let Err(e) = theme::keep(self.themes.before()) {
            return self.themes.say(&t!("I couldn't save it: {}", e));
        }
        self.themes.widget.set_visible(false);
        self.theme_changed();
        self.show_settings(0);
    }

    fn change_setting(self: &Rc<Self>, choice: usize, step: isize) {
        let mut settings = self.settings.get();
        if let Err(e) = settings.change(choice, step, &state::file()) {
            eprintln!("folha: couldn't save the setting: {e}");
        }
        self.wear(settings);
    }

    /// Something outside may have changed the settings, like `folha config`.
    fn settings_changed(self: &Rc<Self>) {
        let state = state::load(&state::file()).unwrap_or_default();
        // The themes' shelf shows one that isn't saved yet.
        if self.themes.is_open() || *self.known.borrow() == *state.settings() {
            return;
        }
        let books = self.known.replace(state.settings().clone())["books"] != state.settings()["books"];
        let before = theme::chosen();
        theme::restore();
        if theme::chosen() != before {
            theme::paint();
            self.theme_changed();
        }
        let settings = Settings::load(&state::file());
        if settings != self.settings.get() {
            self.wear(settings);
        }
        if books && self.reader.borrow().is_none() {
            self.refresh();
        }
        if self.options.is_open() && !self.sheet.is_open() {
            self.show_settings(self.options.chosen());
        }
    }

    fn wear(self: &Rc<Self>, settings: Settings) {
        let before = self.settings.replace(settings);
        let renamed = (settings.language(), settings.vim()) != (before.language(), before.vim());
        self.dress();
        if renamed {
            panel::use_vim(settings.vim());
            lang::set(settings.language());
            self.redraw(true);
            self.home.write_again();
            self.reader.borrow().iter().for_each(|reader| reader.show_status());
        }
    }

    /// The covers are drawn in the theme's colors too.
    pub fn theme_changed(self: &Rc<Self>) {
        self.dress();
        self.redraw(true);
        self.time.widget.queue_draw();
        self.themes.read_again();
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
        let mut books: Vec<Book> = vec![];
        for (i, Kept { key, title, path, highlight }) in kept.iter().enumerate() {
            if i == 0 || kept[i - 1].key != *key {
                let percent = state.position(key).percent.unwrap_or(0.0);
                books.push(Book { title: title.clone(), blocks: self.home.chapters(path), percent, highlights: vec![] });
            }
            books.last_mut().expect("the first one starts a book").highlights.push(highlight.clone());
        }
        let rows = self.quotes.rows(books);
        self.kept.replace(kept);
        self.cover_up(true);
        let nothing = tr("No highlights yet. While reading, v picks a passage and enter highlights it.");
        let count = poster::plural(rows.len(), tr("passage"), tr("passages")).unwrap_or_default();
        let keys = if rows.is_empty() { "esc back" } else { "↑ ↓ choose · esc back" };
        self.highlights.show(tr("Highlights"), nothing, tr(keys), rows, selected);
        self.highlights.set_detail(&count);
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
        let (key, highlight) = {
            let Kept { key, highlight, .. } = &self.kept.borrow()[row];
            (key.clone(), highlight.clone())
        };
        let detail = match (highlight.note.is_empty(), highlight.sent) {
            (true, false) => "",
            (true, true) => tr("The copy in your notes stays."),
            (false, false) => tr("Your note on it goes too."),
            (false, true) => tr("Your note on it goes too. The copy in your notes stays."),
        };
        let app = self.clone();
        self.confirm.ask(tr("Delete this highlight?"), &format!("“{}”", highlight.text.trim()), detail, [tr("cancel"), tr("delete")], move || {
            let place = (highlight.chapter, highlight.offset);
            let dropped = state::change_highlights(&state::file(), &key, |all| {
                all.retain(|h| (h.chapter, h.offset) != place);
            });
            app.highlights_changed(dropped, row);
        });
    }

    /// Shows the panel and the page as they are now, or why the change wasn't saved.
    fn highlights_changed(self: &Rc<Self>, saved: std::io::Result<()>, row: usize) {
        if self.highlights.is_open() {
            self.show_highlights(row);
        }
        if let Err(e) = saved {
            eprintln!("folha: couldn't save the highlights: {e}");
            self.highlights.set_hint(&t!("I couldn't save it: {}", e));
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
        self.highlights.set_hint(&t!("{} copied from {} · paste them in your note", book.len(), title));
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
        if !new.is_empty() && notes::folder().is_none() {
            return self.choose_folder(tr("Notes folder"), "notes", glib::home_dir(), move |app| app.send_highlights(row));
        }
        self.highlights.set_hint(&if new.is_empty() {
            t!("the highlights of {} are already in your notes", title)
        } else {
            match self.to_notes(&source, &key, None, &new) {
                Ok((_, note)) => {
                    self.show_highlights(row);
                    t!("{} in the note {}", poster::plural(new.len(), tr("passage"), tr("passages")).unwrap_or_default(), note)
                }
                Err(e) => e,
            }
        });
    }

    /// Writes in the book's note and remembers which highlights are there.
    fn to_notes(&self, source: &Source, key: &str, summary: Option<(&Summary, &str)>, highlights: &[Highlight]) -> Result<(String, String), String> {
        let folder = notes::folder().ok_or(tr("not chosen yet"))?;
        let written = notes::save(&folder, source, summary, highlights).map_err(|e| t!("I couldn't write the note: {}", e))?;
        let sent = state::change_highlights(&state::file(), key, |all| {
            for highlight in all {
                highlight.sent |= highlights.iter().any(|h| (h.chapter, h.offset) == (highlight.chapter, highlight.offset));
            }
        });
        sent.map_err(|e| t!("I couldn't save it: {}", e))?;
        Ok(written)
    }

    fn ask_summary(self: &Rc<Self>, reader: &Reader) {
        let part = reader.part();
        let state = state::load(&state::file()).unwrap_or_default();
        let key = reader.key_in_state();
        let summary = state.summaries(&key).into_iter().find(|s| s.chapter == *part.files.start()).unwrap_or_default();
        let highlights: Vec<_> = state.highlights(&key).into_iter().filter(|h| part.files.contains(&h.chapter)).collect();
        self.cover_up(true);
        let old = |question: &str| summary.answers.iter().find(|(asked, _)| asked == question).map(|(_, answer)| answer.clone()).unwrap_or_default();
        let mut questions = state.questions();
        if questions.is_empty() {
            questions.push(String::new());
        }
        // An answer stays, even if its question isn't asked anymore.
        let gone: Vec<_> = summary.answers.iter().map(|(question, _)| question).filter(|question| !questions.contains(question)).cloned().collect();
        let answers: Vec<_> = questions.into_iter().chain(gone).map(|question| (question.clone(), old(&question))).collect();
        self.form.show(&part.name, &answers, &highlights);
    }

    fn save_summary(self: &Rc<Self>) {
        let Some(reader) = self.reader.borrow().clone() else { return };
        let answers = self.form.texts();
        if answers.is_empty() {
            return self.close_layer();
        }
        let part = reader.part();
        let key = reader.key_in_state();
        let state = state::load(&state::file()).unwrap_or_default();
        let chapter = *part.files.start();
        let old = state.summaries(&key).into_iter().find(|s| s.chapter == chapter).unwrap_or_default();
        let mut summary = Summary { chapter, section: part.name.clone(), answers, at: state::now(), block: old.block.clone() };
        // Here first, so that nothing is lost if the note can't be written.
        if let Err(e) = state::save_summary(&state::file(), &key, &summary) {
            return reader.say(&t!("I couldn't save the summary: {}", e));
        }
        if notes::folder().is_none() {
            self.close_layer();
            return reader.say(tr("summary saved · choose a notes folder in the settings to keep it there too"));
        }
        let new: Vec<_> = state.highlights(&key).into_iter().filter(|h| part.files.contains(&h.chapter) && !h.sent).collect();
        let (title, author) = (reader.title(), reader.author());
        let source = Source { title: &title, author: &author, address: article_address(&reader.path, &key) };
        let notice = match self.to_notes(&source, &key, Some((&summary, &old.block)), &new) {
            Ok((block, note)) => {
                summary.block = block;
                match state::save_summary(&state::file(), &key, &summary) {
                    Ok(()) => t!("summary saved in the note {}", note),
                    Err(e) => t!("the summary is in the note, but I couldn't save it here: {}", e),
                }
            }
            Err(e) => t!("summary saved only in folha: {}", e),
        };
        self.close_layer();
        reader.say(&notice);
    }

    /// The open book's numbers, or everything's on the other screens.
    fn show_numbers(self: &Rc<Self>) {
        self.cover_up(true);
        let reader = self.reader.borrow().clone();
        match reader {
            Some(reader) => self.fill_book_numbers(&reader.key_in_state(), &reader.title(), Some(&reader.path)),
            None => self.time.show(self.period.get()),
        }
    }

    fn show_book_numbers(self: &Rc<Self>, key: &str) {
        let known = self.entries.borrow().iter().find(|e| e.key == key).map(|e| (e.title.clone(), e.path.clone()));
        // The log remembers the ones that are gone from the folder.
        let title = known.as_ref().map(|(title, _)| title.clone())
            .or_else(|| stats::load(&log::file()).into_iter().find(|r| r.book == key).map(|r| r.title));
        self.fill_book_numbers(key, title.as_deref().unwrap_or(tr("Book")), known.as_ref().map(|(_, path)| path));
    }

    fn fill_book_numbers(&self, key: &str, title: &str, path: Option<&PathBuf>) {
        let readings = stats::load(&log::file());
        let pace = stats::pace(&readings, Some(key));
        let position = state::load(&state::file()).unwrap_or_default().position(key);
        let mut parts = vec![];
        let mut left = None;
        if let Some(mut book) = path.and_then(|path| Epub::open(path).ok()) {
            let headings = book.contents();
            parts = epub::parts(&book.title, &headings, book.spine.len());
            let words: Vec<_> = (0..book.spine.len()).map(|chapter| book.words(chapter) as f64).collect();
            if let (Some(pace), Some(percent), true) = (pace, position.percent, position.chapter < words.len()) {
                let (start, end) = (book.progress(position.chapter, 0.0), book.progress(position.chapter, 1.0));
                let here = ((end - percent / 100.0) / (end - start).max(1e-9)).clamp(0.0, 1.0);
                let ahead = words[position.chapter] * here + words[position.chapter + 1..].iter().sum::<f64>();
                left = Some(stats::expected(ahead, 0.0, 0.0, pace));
            }
        }
        self.time.show_book(key, title, left, &parts);
    }

    fn show_poster(self: &Rc<Self>, period: Period) {
        self.period.set(period);
        let readings = stats::load(&log::file());
        let span = period.span();
        let totals = stats::totals(readings.iter().filter(|r| span.contains(&r.at)));
        self.time.widget.set_can_focus(false);
        self.poster.set_visible(true);
        self.picture.set_paintable(gdk::Paintable::NONE);
        if totals.pages == 0 {
            return self.poster_hint.set_markup(&hint(&t!("nothing read: {} · ← → change the period · esc back", report::period_name(period))));
        }
        let state = state::load(&state::file()).unwrap_or_default();
        let theme = Theme::load();
        let entries = self.entries.borrow();
        let entry = |key: &str| entries.iter().find(|e| e.key == key);
        let covers = totals.books.iter().take(4).map(|book| {
            (book.title.clone(), entry(&book.key).and_then(|e| cover_dots(&e.path, &theme, -1, poster::COVER_HEIGHT)))
        }).collect();
        let articles = totals.books.iter().filter(|book| entry(&book.key).is_some_and(|e| article_address(&e.path, &e.key).is_some())).count();
        // The reader's own words first; then the last thing highlighted.
        let ideas = totals.books.iter().flat_map(|book| {
            state.summaries(&book.key).into_iter().filter_map(|s| Some((s.at, s.answers.into_iter().next()?.1, book.title.clone())))
        });
        let highlights = totals.books.iter().flat_map(|book| {
            state.highlights(&book.key).into_iter().filter(|h| h.text.chars().count() < 180).map(|h| (h.at, h.text, book.title.clone()))
        });
        let last = |all: Vec<(u64, String, String)>| all.into_iter().filter(|(at, ..)| span.contains(at)).max_by_key(|(at, ..)| *at);
        let quote = last(ideas.collect()).or_else(|| last(highlights.collect()));
        let quote = quote.map(|(_, text, title)| (text.split_whitespace().collect::<Vec<_>>().join(" "), title));
        let page = Poster { period, totals, articles, covers, quote };
        self.picture.set_paintable(poster::draw(&self.window, &theme, &page).as_ref());
        self.poster_hint.set_markup(&hint(tr("g saves the image · ← → change the period · m month · a year · esc back")));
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
            Ok(()) if !state::vanishes(&path) => t!("saved in {}", path.display()),
            _ => t!("I couldn't save it in {}", path.display()),
        });
    }

    fn ask_note(&self, key: &str, chapter: usize, offset: u64, note: &str) {
        self.noting.replace(Some((key.to_owned(), chapter, offset)));
        self.ask(tr("note"), note, tr("enter saves · esc leaves it as it was"));
    }

    fn ask(&self, what: &str, text: &str, hint: &str) {
        self.note.set_placeholder_text(Some(what));
        self.note.set_text(text);
        self.written.replace(text.to_owned());
        self.prompt_hint.set_markup(&panel::hint(hint));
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
        let hint = if self.downloading.get() { tr("still downloading the last one…") } else { tr("enter saves the article · esc back") };
        self.ask(tr("article address"), "", hint);
        let app = self.clone();
        self.window.clipboard().read_text_async(gio::Cancellable::NONE, move |text| {
            let copied = text.ok().flatten().filter(|text| text.contains("://"));
            if let Some(url) = copied.and_then(|text| article::address(&text)).filter(|_| app.linking.get() && app.note.text().is_empty()) {
                app.note.set_text(&url);
                app.note.set_position(-1);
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
            return self.prompt_hint.set_text(tr("that doesn't look like an address · esc back"));
        };
        self.downloading.set(true);
        self.prompt_hint.set_text(tr("downloading…"));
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
                        1 => tr(" · 1 image didn't download").into(),
                        n => t!(" · {} images didn't download", n),
                    };
                    t!("enter opens · saved in {}: {}{}", shelf_name(article::SHELF), name, images)
                }
                Err(e) => t!("{} · esc back", e),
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
