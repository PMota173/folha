use std::{cell::{Cell, RefCell}, collections::HashSet, path::{Path, PathBuf}, rc::{Rc, Weak}, sync::Arc, time::{Duration, Instant}};

use gtk4::{self as gtk, gdk, gio, glib, prelude::*};
use serde_json::Value;
use webkit6::{NetworkSession, PolicyDecisionType, UserContentInjectedFrames, UserScript,
    UserScriptInjectionTime, UserStyleLevel, UserStyleSheet, WebContext, WebView, prelude::*};

use crate::{lang::tr, assistant::{self, Question}, dictionary, epub::{Epub, Heading, Part, Survey, chapter_depth, parts}, log::{self, Clock}, panel::{Pages, Panel, Row, foot, hint, label}, pen::Canvas, poster::plural, ruler, settings::{Bar, Settings}, shelf::draw_ribbon, state::{self, Highlight, Mark}, stats, theme::Theme};

/// More than this and the search words are too common to help.
const MAX_HITS: usize = 300;
/// Words that fill a square in the contents, and the most squares a chapter gets.
const PAGE: usize = 300;
const SQUARES: usize = 30;
const WORLD: &str = "folha";
/// Books get their own files and nothing else: no scripts, no network.
const POLICY: &str = "default-src 'none'; img-src folha: data:; font-src folha: data:; \
    style-src folha: data: 'unsafe-inline'; media-src folha: data:";

/// How long a page may take before folha says that something is wrong. The web view can freeze without an error.
const PATIENCE: Duration = Duration::from_secs(10);

/// The page on screen, in offsets into the chapter's text.
#[derive(Clone, Default)]
struct Page {
    /// Which one of the chapter's, from 0.
    number: u64,
    offset: u64,
    start: u64,
    end: u64,
    percent: f64,
    text: String,
    /// What there is to read from here on, for the sample in the settings.
    ahead: String,
    status: String,
    /// Heading the page is under.
    section: String,
}

/// Where a row leads: a chapter and a query for the page.
type Target = (usize, String);

#[derive(Clone, Copy, PartialEq)]
enum Peek {
    /// Until some time after its last move.
    Mouse(Instant),
    /// Until the next key.
    Tab,
}

/// What the bar goes without in a narrow window, from the first to go. `?` has them all.
const EXTRA: [usize; 6] = [6, 5, 4, 7, 3, 1];
/// The same while choosing a passage, with an assistant and without.
const EXTRA_CHOOSING: [&[usize]; 2] = [&[4, 5, 3, 2, 6, 1], &[2, 3, 1]];

/// As much of the bar as there is room for.
fn fit(bar: &str, extra: &[usize], fits: impl Fn(&str) -> bool) -> String {
    let mut parts: Vec<_> = bar.split(" · ").map(Some).collect();
    let text = |parts: &[Option<&str>]| parts.iter().flatten().copied().collect::<Vec<_>>().join(" · ");
    for extra in extra {
        if fits(&text(&parts)) {
            break;
        }
        parts[*extra] = None;
    }
    text(&parts)
}

/// What can be done with a chosen passage.
fn passage_keys() -> &'static str {
    if assistant::chosen().is_some() {
        tr("enter highlights · n note · e explains · t translates · c example · y copies")
    } else {
        tr("enter highlights · n note · y copies")
    }
}

/// What the reader needs the app to ask.
pub enum Ask {
    /// A note on the highlight at this chapter and offset.
    Note(usize, u64),
    /// A summary of the chapter being read, before going on to the next one.
    Summary,
    /// The book is over: back to the shelf.
    Home,
}

pub struct Reader {
    pub path: PathBuf,
    book: RefCell<Epub>,
    headings: Vec<Heading>,
    parts: Vec<Part>,
    view: WebView,
    ruler: Canvas,
    percent: Rc<Cell<f64>>,
    /// How much is left of the chapter.
    left: gtk::Label,
    time_left: Cell<Option<f64>>,
    /// Words and figures of each file, counted when the contents are first shown.
    survey: std::cell::OnceCell<Vec<Arc<Survey>>>,
    place: gtk::Label,
    status: gtk::Label,
    /// The view and its status line, under the panel.
    layout: gtk::Box,
    panel: Panel,
    /// Dictionary and the AI's answers, with the page in sight.
    answer: Panel,
    /// Words on the page, to complete what is typed.
    words: RefCell<Vec<String>>,
    /// The text of the open dictionary.
    dictionary: RefCell<std::sync::Arc<String>>,
    question: RefCell<gio::Cancellable>,
    /// Shown for a moment in place of the section.
    notice: RefCell<String>,
    /// Words per minute, once known.
    pace: Cell<Option<f64>>,
    /// First files of the chapters already asked about.
    asked: RefCell<HashSet<usize>>,
    /// Whether the next chapter waits for the answer.
    waiting: Cell<bool>,
    targets: RefCell<Vec<Target>>,
    /// Addresses of the links in the answer panel.
    links: RefCell<Vec<String>>,
    /// Whether the panel shows the end of the book.
    ending: Cell<bool>,
    /// Hangs over a page with a bookmark.
    ribbon: Canvas,
    footer: gtk::Box,
    /// Whether the ruler and the footer are only there when they have something to say.
    clean: Cell<bool>,
    pub widget: gtk::Overlay,
    chapter: Cell<usize>,
    /// Between asking for a chapter and hearing back from it.
    loading: Cell<bool>,
    /// Says that the page isn't coming, in its place.
    late: gtk::Label,
    /// How many pages were asked for, to know which one a wait was for.
    loads: Cell<usize>,
    /// Where the web view finds this book. WebKit keeps pictures by address, and books repeat names like cover.jpg.
    address: String,
    page: RefCell<Page>,
    marks: RefCell<Vec<Mark>>,
    /// Chapters and offsets to return to after a jump.
    trail: RefCell<Vec<(usize, u64)>>,
    /// Whether text to highlight is being chosen.
    choosing: Cell<bool>,
    /// What can be done with the text chosen with the mouse, beside it. With the keys that is in the bar: the menu
    /// would be over the lines to choose next.
    menu: gtk::Label,
    /// Left, top and bottom of the chosen text in the view.
    chosen_at: Cell<Option<[i32; 3]>>,
    /// What can be done with the book, in place of the chapter's name.
    bar: gtk::Label,
    wanted: Cell<Bar>,
    /// Whether the bar was called for now, by the mouse or by tab.
    peek: Cell<Option<Peek>>,
    pointer: Cell<Option<(f64, f64)>>,
    /// The page being read, as it goes to the log, and for how long.
    visit: RefCell<Option<Value>>,
    clock: RefCell<Clock>,
    ask: Box<dyn Fn(Ask)>,
}

impl Reader {
    pub fn open(
        path: &Path,
        theme: &Theme,
        settings: &Settings,
        ask: impl Fn(Ask) + 'static,
    ) -> Result<Rc<Self>, String> {
        let book = RefCell::new(Epub::open(path)?);
        let headings = book.borrow_mut().contents();
        let parts = parts(&book.borrow().title, &headings, book.borrow().spine.len());
        let view = VIEW.with(Clone::clone);
        if let Some(previous) = view.parent().and_downcast::<gtk::Box>() {
            previous.remove(&view);
        }
        let ruler = Canvas::new(-1, ruler::MARK as i32 + 12);
        let percent = Rc::new(Cell::new(0.0));
        let (blocks, at) = (ruler::blocks(&book.borrow(), &parts), percent.clone());
        ruler.set_draw(move |pen, width, _| ruler::draw(pen, 24.0, width - 48.0, 12.0, &blocks, at.get(), false));
        let bar = foot("bar");
        bar.set_hexpand(true);
        let place = label("", "title");
        place.set_hexpand(true);
        let left = label("", "title");
        let status = label("", "dim");
        let footer = gtk::Box::builder().spacing(28).css_classes(["status", "reading"]).build();
        footer.append(&bar);
        footer.append(&place);
        footer.append(&left);
        // Arrows come from another font, taller than the letters. An unseen one keeps their room, or the page would change size with the hint.
        let arrow = gtk::Label::builder().label("<b>↑</b>").use_markup(true).opacity(0.0).accessible_role(gtk::AccessibleRole::Presentation).build();
        let end = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        end.append(&arrow);
        end.append(&status);
        footer.append(&end);
        let layout = gtk::Box::new(gtk::Orientation::Vertical, 0);
        layout.append(&view);
        layout.append(&ruler);
        layout.append(&footer);
        let panel = Panel::new();
        let widget = gtk::Overlay::builder().child(&layout).build();
        let ribbon = Canvas::new(26, 70);
        ribbon.set_halign(gtk::Align::End);
        ribbon.set_valign(gtk::Align::Start);
        ribbon.set_margin_end(44);
        ribbon.set_can_target(false);
        ribbon.set_visible(false);
        ribbon.set_accessible_role(gtk::AccessibleRole::Img);
        ribbon.update_property(&[gtk::accessible::Property::Label(tr("bookmarked"))]);
        ribbon.set_draw(|pen, width, height| draw_ribbon(pen, 2.0, 0.0, width - 4.0, height - 4.0));
        widget.add_overlay(&ribbon);
        let late = gtk::Label::builder()
            .label(format!("{}\n\n{}", tr("This page is taking too long."),
                t!("If it doesn't come, close folha and open it again. If that keeps happening, please report it at {}", "\ngithub.com/PMota173/folha/issues")))
            .max_width_chars(52)
            .wrap(true).justify(gtk::Justification::Center).halign(gtk::Align::Center).valign(gtk::Align::Center)
            .css_classes(["empty"]).can_target(false).visible(false).build();
        widget.add_overlay(&late);
        let menu = foot("float");
        menu.set_halign(gtk::Align::Start);
        menu.set_valign(gtk::Align::Start);
        menu.set_visible(false);
        widget.add_overlay(&menu);
        widget.add_overlay(&panel.widget);
        let answer = Panel::sheet();
        widget.add_overlay(&answer.widget);

        let state = state::load(&state::file()).unwrap_or_default();
        let saved = state.position(&book.borrow().key);
        let marks = state.marks(&book.borrow().key);
        let reader = Rc::new(Reader {
            path: std::path::absolute(path).unwrap_or_else(|_| path.to_owned()),
            book,
            headings,
            parts,
            view: view.clone(),
            ruler,
            percent,
            left,
            time_left: Cell::new(None),
            survey: std::cell::OnceCell::new(),
            place,
            status,
            layout,
            panel,
            answer,
            words: RefCell::default(),
            dictionary: RefCell::default(),
            question: RefCell::default(),
            notice: RefCell::default(),
            pace: Cell::new(None),
            asked: RefCell::default(),
            waiting: Cell::new(false),
            targets: RefCell::default(),
            links: RefCell::default(),
            ending: Cell::new(false),
            ribbon,
            footer,
            clean: Cell::new(settings.hides_footer()),
            widget,
            chapter: Cell::new(0),
            loading: Cell::new(false),
            late,
            loads: Cell::new(0),
            address: format!("folha://book-{}", OPENED.replace(OPENED.get() + 1)),
            page: RefCell::default(),
            marks: RefCell::new(marks),
            trail: RefCell::default(),
            choosing: Cell::new(false),
            menu,
            chosen_at: Cell::default(),
            bar,
            wanted: Cell::new(settings.bar()),
            peek: Cell::default(),
            pointer: Cell::default(),
            visit: RefCell::default(),
            clock: RefCell::default(),
            ask: Box::new(ask),
        });
        // Until the page arrives, the view still shows the previous book.
        view.set_opacity(0.0);
        OPEN.set(Rc::downgrade(&reader));
        dress(&view, theme, settings);

        let weak = Rc::downgrade(&reader);
        reader.layout.connect_can_focus_notify(move |_| {
            weak.upgrade().inspect(|reader| reader.run_clock());
        });
        let weak = Rc::downgrade(&reader);
        reader.ruler.connect_resized(move |_, _| {
            let weak = weak.clone();
            // Sizes can't change in the middle of handing them out.
            glib::idle_add_local_once(move || {
                weak.upgrade().inspect(|reader| reader.show_status());
            });
        });
        let motion = gtk::EventControllerMotion::new();
        // Before the web view, which keeps the moves over it.
        motion.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(&reader);
        motion.connect_motion(move |_, x, y| {
            weak.upgrade().inspect(|reader| reader.pointed(x, y));
        });
        reader.layout.add_controller(motion);

        let weak = Rc::downgrade(&reader);
        reader.panel.connect_chosen(move |row| {
            let Some(reader) = weak.upgrade() else { return };
            let target = reader.targets.borrow().get(row).cloned();
            if let Some((chapter, target)) = target {
                reader.close_panel();
                reader.jump(chapter, &target);
            }
        });
        let weak = Rc::downgrade(&reader);
        reader.panel.connect_search(move |words| {
            weak.upgrade().inspect(|reader| reader.search(words));
        });

        let weak = Rc::downgrade(&reader);
        reader.answer.connect_chosen(move |row| {
            let Some(reader) = weak.upgrade() else { return };
            let link = reader.links.borrow().get(row).cloned();
            if let Some(link) = link {
                reader.close_panel();
                reader.follow(&link);
            }
        });
        let weak = Rc::downgrade(&reader);
        reader.answer.connect_typed(move |typed| {
            weak.upgrade().inspect(|reader| reader.define(typed));
        });

        let chapter = if saved.chapter < reader.book.borrow().spine.len() { saved.chapter } else { 0 };
        reader.load(chapter, &format!("?at={}", saved.offset));
        Ok(reader)
    }

    pub fn title(&self) -> String {
        self.book.borrow().title.clone()
    }

    pub fn focus(&self) {
        self.view.grab_focus();
    }

    pub fn key_in_state(&self) -> String {
        self.book.borrow().key.clone()
    }

    pub fn dress(&self, theme: &Theme, settings: &Settings) {
        dress(&self.view, theme, settings);
        self.clean.set(settings.hides_footer());
        self.wanted.set(settings.bar());
        self.peek.take();
        self.show_status();
        if !self.loading.get() {
            self.run("folha.relayout()", |_| {});
        }
    }

    /// If an address is inside the open book.
    fn owns(&self, uri: &str) -> bool {
        uri.strip_prefix(&self.address).is_some_and(|rest| rest.starts_with('/'))
    }

    /// `target` is the query: `?at=…`, `?id=…`, or nothing. Never a `#id`, which WebKit would scroll to.
    fn load(&self, chapter: usize, target: &str) {
        self.chapter.set(chapter);
        self.loading.set(true);
        self.late.set_visible(false);
        let (address, load) = (self.address.clone(), self.loads.get() + 1);
        self.loads.set(load);
        glib::timeout_add_local_once(PATIENCE, move || {
            let still = |reader: &Rc<Reader>| reader.address == address && reader.loads.get() == load && reader.loading.get();
            if let Some(reader) = open_reader().filter(still) {
                // The chapter before is still there, under the text.
                reader.view.set_opacity(0.0);
                reader.late.set_visible(true);
            }
        });
        let path = glib::Uri::escape_string(&self.book.borrow().spine[chapter], Some("/"), false);
        self.view.load_uri(&format!("{}/{path}{target}", self.address));
    }

    fn run(&self, script: &str, done: impl FnOnce(Option<String>) + 'static) {
        self.view.evaluate_javascript(script, Some(WORLD), None, gio::Cancellable::NONE, move |result| {
            done(result.ok().map(|value| value.to_str().into()));
        });
    }

    fn turn(&self, step: i32) {
        if !self.loading.get() {
            self.run(&format!("folha.turn({step})"), |_| {});
        }
    }

    fn go(&self, chapter: usize, target: &str) {
        if chapter == self.chapter.get() && !self.loading.get() {
            self.run(&format!("folha.go({})", Value::from(target)), |_| {});
        } else {
            self.load(chapter, target);
        }
    }

    /// Like `go`, but leaves a way back.
    pub fn jump(&self, chapter: usize, target: &str) {
        self.trail.borrow_mut().push((self.chapter.get(), self.page.borrow().offset));
        self.go(chapter, target);
    }

    fn back(&self) {
        let last = self.trail.borrow_mut().pop();
        if let Some((chapter, offset)) = last {
            self.go(chapter, &format!("?at={offset}"));
        }
    }

    /// To the next chapter, or to the start of this one and then of the one before. A file can have many.
    fn skip(self: &Rc<Self>, step: isize) {
        if self.loading.get() {
            return;
        }
        let depth = chapter_depth(&self.title(), &self.headings);
        self.find_section(step > 0, move |reader, section| {
            let order = reader.reading_order();
            let section = section.and_then(|section| order.iter().position(|i| *i == section));
            let mut chapters = order.iter().map(|i| &reader.headings[*i]).enumerate().filter(|(_, h)| h.depth <= depth);
            let after = |i: usize| section.is_none_or(|section| i > section);
            let found = if step > 0 { chapters.find(|(i, _)| after(*i)) } else { chapters.rfind(|(i, _)| !after(*i)) };
            if let Some((_, heading)) = found.filter(|_| !reader.loading.get()) {
                reader.jump(heading.chapter, &target(&heading.id));
            } else if step < 0 && (reader.chapter.get(), reader.page.borrow().number) != (0, 0) {
                reader.jump(0, "?at=0");
            }
        });
    }

    /// To a fraction of the book, from 0 to 1.
    fn jump_to(&self, fraction: f64) {
        if self.loading.get() {
            return;
        }
        let (chapter, inside) = {
            let book = self.book.borrow();
            let chapter = (0..book.spine.len()).rfind(|chapter| book.progress(*chapter, 0.0) <= fraction).unwrap_or(0);
            let (from, to) = (book.progress(chapter, 0.0), book.progress(chapter, 1.0));
            (chapter, (fraction - from) / (to - from).max(1e-9))
        };
        self.jump(chapter, &format!("?part={inside}"));
    }

    /// Notes and links of the page with what they lead to, or only the one to an address.
    fn show_links(self: &Rc<Self>, only: Option<&str>) {
        if self.loading.get() {
            return;
        }
        let (reader, only) = (self.clone(), only.map(str::to_owned));
        self.run(&format!("folha.links({})", Value::from(only.clone())), move |links| {
            let links: Vec<(String, String, bool)> = links.and_then(|links| serde_json::from_str(&links).ok()).unwrap_or_default();
            let mut files = serde_json::Map::new();
            for (link, ..) in &links {
                let Some(path) = link.strip_prefix(&reader.address).map(|rest| rest.split('#').next().unwrap_or(rest)) else { continue };
                if files.contains_key(path) || book_path(path) == reader.book.borrow().spine[reader.chapter.get()] {
                    continue;
                }
                if let Ok((data, mime)) = reader.book.borrow_mut().resource(&book_path(path))
                    && ["application/xhtml+xml", "text/html"].contains(&mime.as_str())
                {
                    let text = String::from_utf8_lossy(&data);
                    files.insert(path.into(), serde_json::json!([mime, text.trim_start_matches('\u{feff}')]));
                }
            }
            let script = format!("folha.previews({}, {})", serde_json::json!(links), Value::from(files));
            let again = reader.clone();
            reader.run(&script, move |texts| {
                let texts: Vec<String> = texts.and_then(|texts| serde_json::from_str(&texts).ok()).unwrap_or_default();
                again.present_links(links, texts, only);
            });
        });
    }

    fn present_links(self: &Rc<Self>, links: Vec<(String, String, bool)>, texts: Vec<String>, only: Option<String>) {
        // A mark that leads nowhere readable is just a link.
        if let Some(only) = only.as_ref().filter(|_| texts.iter().all(String::is_empty)) {
            return self.follow(only);
        }
        let rows = links.iter().zip(&texts).map(|((_, label, note), text)| {
            let line = gtk::Label::builder()
                .xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).css_classes(["note"]).max_width_chars(100).halign(gtk::Align::Start).build();
            let [label, text] = [label, text].map(|text| glib::markup_escape_text(text));
            line.set_markup(&if *note { format!("<b>{label}</b>  {text}") } else { format!("<b>{label}</b>  <span alpha='75%'>{text}</span>") });
            Row { body: Some(line.upcast()), ..Row::default() }
        }).collect();
        let notes = links.iter().filter(|(.., note)| *note).count();
        let keys = if links.is_empty() { tr("esc back") } else { tr("enter goes there · backspace returns · esc back") };
        self.links.replace(links.into_iter().map(|(link, ..)| link).collect());
        self.layout.set_can_focus(false);
        let name = if only.is_some() { tr("Note") } else if notes > 0 { tr("Notes and links") } else { tr("Links") };
        self.answer.show(name, tr("No notes or links on this page."), keys, rows, 0);
    }

    /// The last page was turned.
    fn show_end(self: &Rc<Self>) {
        self.close_visit();
        let key = self.key_in_state();
        let readings: Vec<_> = stats::load(&log::file()).into_iter().filter(|r| r.book == key).collect();
        let days: HashSet<_> = readings.iter().filter_map(|r| {
            glib::DateTime::from_unix_local(r.at as i64).ok().map(|day| (day.year(), day.day_of_year()))
        }).collect();
        let seconds: f64 = readings.iter().map(|r| r.seconds).sum();
        let kept = state::load(&state::file()).unwrap_or_default().highlights(&key).len();
        let done: Vec<_> = [
            (seconds >= 60.0).then(|| stats::duration(seconds)),
            plural(days.len(), tr("day"), tr("days")),
            plural(kept, tr("highlight"), tr("highlights")),
        ].into_iter().flatten().collect();
        self.layout.set_can_focus(false);
        self.ending.set(true);
        self.panel.show_end(&self.title(), &self.author(), &done.join(" · "), tr("enter goes to the shelf · d highlights · s time · esc back to the book"));
    }

    /// Whether the key was handled here, or must reach the focused widget; `None` leaves it to the app.
    pub fn key(self: &Rc<Self>, key: gdk::Key, shift: bool) -> Option<bool> {
        use gdk::Key;
        for panel in [&self.answer, &self.panel] {
            if panel.is_open() {
                if key == Key::Escape {
                    self.close_panel();
                    return Some(true);
                }
                if self.ending.get() {
                    match key {
                        Key::Return | Key::KP_Enter => (self.ask)(Ask::Home),
                        Key::d | Key::s => {
                            self.close_panel();
                            return None;
                        }
                        Key::Up | Key::Left | Key::Page_Up => self.close_panel(),
                        Key::q => return None,
                        _ => {}
                    }
                    return Some(true);
                }
                return panel.key(key);
            }
        }
        if self.choosing.get() {
            self.choose_key(key, shift);
            return Some(true);
        }
        let peek = self.peek.get();
        if key == Key::Tab || peek == Some(Peek::Tab) {
            self.peek.set((key == Key::Tab && peek.is_none()).then_some(Peek::Tab));
            self.show_status();
        }
        match key {
            Key::space if shift => self.turn(-1),
            Key::Down | Key::Right if shift => self.skip(1),
            Key::Up | Key::Left if shift => self.skip(-1),
            Key::space | Key::Down | Key::Right | Key::Page_Down => self.turn(1),
            Key::Up | Key::Left | Key::Page_Up => self.turn(-1),
            Key::BackSpace => self.back(),
            Key::f => self.show_links(None),
            _ if key.to_unicode().is_some_and(|c| c.is_ascii_digit()) => {
                let tenth = key.to_unicode().and_then(|c| c.to_digit(10)).unwrap_or(0);
                self.jump_to(f64::from(tenth) / 10.0);
            }
            Key::Tab => {}
            Key::t => self.show_contents(),
            Key::slash => {
                self.layout.set_can_focus(false);
                self.panel.show_search();
            }
            Key::v => self.choose(),
            Key::w => self.show_dictionary(""),
            Key::r if !self.loading.get() => (self.ask)(Ask::Summary),
            Key::m => self.toggle_mark(),
            Key::b => self.show_marks(),
            Key::question => self.show_keys(),
            _ => return None,
        }
        Some(true)
    }

    fn show_panel(&self, name: &str, nothing: &str, rows: Vec<Row>, targets: Vec<Target>, selected: usize) {
        // Otherwise the selection could walk into the page underneath.
        self.layout.set_can_focus(false);
        let keys = if targets.is_empty() { tr("esc back") } else { tr("enter opens · esc back") };
        self.targets.replace(targets);
        self.panel.show(name, nothing, keys, rows, selected);
    }

    fn choose(self: &Rc<Self>) {
        if self.loading.get() {
            return;
        }
        self.chosen_at.take();
        let reader = self.clone();
        self.run("folha.choose()", move |some| {
            if some.as_deref() == Some("true") {
                reader.choosing.set(true);
                reader.show_status();
            }
        });
    }

    /// The mouse moved over the page.
    fn pointed(self: &Rc<Self>, x: f64, y: f64) {
        // GTK also tells of it when something changes under a still pointer.
        let before = self.pointer.replace(Some((x, y)));
        if self.wanted.get() != Bar::Mouse || before.is_none_or(|before| before == (x, y)) {
            return;
        }
        if let Some(Peek::Mouse(_)) = self.peek.replace(Some(Peek::Mouse(Instant::now()))) {
            return;
        }
        self.show_status();
        let weak = Rc::downgrade(self);
        glib::timeout_add_local(Duration::from_millis(500), move || {
            let Some(reader) = weak.upgrade() else { return glib::ControlFlow::Break };
            match reader.peek.get() {
                Some(Peek::Mouse(last)) => {
                    let over = reader.pointer.get().is_some_and(|(_, y)| y > f64::from(reader.view.height()));
                    if over || last.elapsed() < Duration::from_secs(3) {
                        return glib::ControlFlow::Continue;
                    }
                    reader.peek.take();
                    reader.show_status();
                }
                Some(Peek::Tab) | None => {}
            }
            glib::ControlFlow::Break
        });
    }

    /// Puts what can be done with the chosen text right under it, or over it when there is no room.
    fn show_menu(&self) {
        let (width, height) = (self.view.width(), self.view.height());
        let Some([left, top, bottom]) = self.chosen_at.get().filter(|_| self.choosing.get() && width > 0) else {
            return self.menu.set_visible(false);
        };
        self.menu.set_markup(&hint(passage_keys()));
        self.menu.set_visible(true);
        // Measures count the margins.
        self.menu.set_margin_start(0);
        self.menu.set_margin_top(0);
        let wide = self.menu.measure(gtk::Orientation::Horizontal, -1).1.min(width - 16);
        let tall = self.menu.measure(gtk::Orientation::Vertical, wide).1;
        self.menu.set_margin_start(left.min(width - wide - 8).max(8));
        self.menu.set_margin_top(if bottom + 8 + tall <= height { bottom + 8 } else if top >= tall + 8 { top - tall - 8 } else { height - tall - 8 });
    }

    fn stop_choosing(&self) {
        self.choosing.set(false);
        self.run("folha.unselect()", |_| {});
        self.show_status();
    }

    fn choose_key(self: &Rc<Self>, key: gdk::Key, shift: bool) {
        use gdk::Key;
        let step = match key.to_lower() {
            Key::Down | Key::Right => 1,
            Key::Up | Key::Left => -1,
            Key::Escape | Key::v | Key::q => return self.stop_choosing(),
            Key::Return | Key::KP_Enter => return self.highlight(false),
            Key::n => return self.highlight(true),
            Key::e => return self.ask_ai(Question::Explain),
            Key::t => return self.ask_ai(Question::Translate),
            Key::c => return self.ask_ai(Question::Example),
            Key::y => return self.copy(),
            _ => return,
        };
        self.chosen_at.take();
        self.show_status();
        self.run(&format!("folha.move({step}, {shift})"), |_| {});
    }

    fn copy(self: &Rc<Self>) {
        let reader = self.clone();
        self.run("folha.chosen()", move |chosen| {
            let Some((_, _, text)) = chosen.and_then(|c| serde_json::from_str::<(u64, u64, String)>(&c).ok()) else { return };
            reader.view.clipboard().set_text(&text);
            reader.stop_choosing();
            reader.say(tr("passage copied"));
        });
    }

    fn highlight(self: &Rc<Self>, with_note: bool) {
        let reader = self.clone();
        self.run("folha.chosen()", move |chosen| {
            let chosen = chosen.and_then(|c| serde_json::from_str::<(u64, u64, String)>(&c).ok());
            let Some((offset, len, text)) = chosen else { return };
            let chapter = reader.chapter.get();
            let new = {
                let page = reader.page.borrow();
                Highlight {
                    chapter, offset, len, percent: page.percent, section: page.section.clone(), text, at: state::now(), ..Highlight::default()
                }
            };
            let key = reader.key_in_state();
            let saved = state::change_highlights(&state::file(), &key, |all| {
                // Highlighting from the same place again keeps the note.
                let old = all.iter().position(|h| (h.chapter, h.offset) == (chapter, offset)).map(|i| all.remove(i));
                all.push(Highlight { note: old.map(|h| h.note).unwrap_or_default(), ..new });
            });
            reader.stop_choosing();
            match saved {
                Ok(()) => {
                    reader.paint();
                    if with_note {
                        (reader.ask)(Ask::Note(chapter, offset));
                    }
                }
                Err(e) => reader.say(&t!("I couldn't save the highlight: {}", e)),
            }
        });
    }

    /// Draws the chapter's highlights.
    pub fn paint(&self) {
        let state = state::load(&state::file()).unwrap_or_default();
        let highlights = state.highlights(&self.book.borrow().key);
        let here = highlights.iter().filter(|h| h.chapter == self.chapter.get());
        let ranges: Vec<Value> = here.map(|h| serde_json::json!([h.offset, h.len])).collect();
        self.run(&format!("folha.paint({})", Value::from(ranges)), |_| {});
    }

    /// The headings as they come in the book, which isn't always how the contents list them.
    fn reading_order(&self) -> Vec<usize> {
        let mut order: Vec<_> = (0..self.headings.len()).collect();
        order.sort_by_key(|i| self.headings[*i].chapter);
        order
    }

    /// Finds the heading the page is under: all those of earlier chapters, plus the ones reached in this one.
    /// Without `here`, those that start on the page don't count.
    fn find_section(self: &Rc<Self>, here: bool, found: impl FnOnce(&Rc<Self>, Option<usize>) + 'static) {
        let current = self.chapter.get();
        let ids: Vec<_> = self.headings.iter().filter(|h| h.chapter == current).map(|h| h.id.as_str()).collect();
        let before = self.headings.iter().filter(|h| h.chapter < current).count();
        let reader = self.clone();
        self.run(&format!("folha.reached({}, {here})", Value::from(ids)), move |reached| {
            let reached = reached.and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
            found(&reader, (before + reached).checked_sub(1).map(|at| reader.reading_order()[at]));
        });
    }

    fn show_dictionary(self: &Rc<Self>, word: &str) {
        if self.loading.get() {
            return;
        }
        let (reader, word) = (self.clone(), word.to_owned());
        self.run("folha.words()", move |words| {
            reader.words.replace(words.and_then(|words| serde_json::from_str(&words).ok()).unwrap_or_default());
            glib::spawn_future_local(async move {
                let dictionary = dictionary::open().await;
                reader.layout.set_can_focus(false);
                let Some(dictionary) = dictionary else {
                    return reader.answer.show_text(tr("Dictionary"), tr("There is no dictionary here yet. Choose one in the settings."), tr("esc back"));
                };
                reader.dictionary.replace(dictionary);
                reader.answer.show_entry(tr("Dictionary"), tr("start typing the word"), &word, tr("completes with the words on the page · esc back"));
            });
        });
    }

    /// Meanings of what is typed and of the words on the page that start with it.
    fn define(&self, typed: &str) {
        let typed = typed.trim().to_lowercase();
        if typed.is_empty() {
            return self.answer.write("");
        }
        let words = self.words.borrow();
        let on_page = words.iter().map(String::as_str).filter(|word| word.starts_with(&typed));
        let dictionary = self.dictionary.borrow();
        let mut found: Vec<(&str, String)> = vec![];
        for (base, meanings) in std::iter::once(typed.as_str()).chain(on_page).flat_map(|word| dictionary::find(&dictionary, word)) {
            if found.iter().any(|(other, _)| *other == base) {
                continue;
            }
            let meanings: Vec<_> = meanings.into_iter().map(glib::markup_escape_text).collect();
            found.push((base, format!("<b>{}</b>  {}", glib::markup_escape_text(base), meanings.join(" · "))));
            if found.len() == 4 {
                break;
            }
        }
        let text: Vec<_> = found.into_iter().map(|(_, text)| text).collect();
        self.answer.write(&if text.is_empty() { tr("I couldn't find that word.").into() } else { text.join("\n\n") });
    }

    /// Sends the chosen passage, with some of the text around it, to the AI.
    fn ask_ai(self: &Rc<Self>, question: Question) {
        let Some(tool) = assistant::chosen() else { return };
        let reader = self.clone();
        self.run("JSON.stringify([folha.chosen(), folha.around()])", move |chosen| {
            let chosen = chosen.and_then(|c| serde_json::from_str::<(String, String)>(&c).ok());
            let Some((chosen, context)) = chosen else { return };
            let Ok((_, _, passage)) = serde_json::from_str::<(u64, u64, String)>(&chosen) else { return };
            reader.stop_choosing();
            reader.layout.set_can_focus(false);
            reader.answer.show_text(question.name(), &t!("asking {}…", assistant::TOOLS[tool].1), tr("esc cancels"));
            let cancel = gio::Cancellable::new();
            reader.question.replace(cancel.clone());
            glib::spawn_future_local(async move {
                let answer = assistant::ask(question, &reader.title(), &context, &passage, &cancel).await;
                if !cancel.is_cancelled() {
                    let text = answer.unwrap_or_else(|e| e);
                    reader.answer.show_text(question.name(), &glib::markup_escape_text(&text), tr("↑ ↓ scroll · esc back"));
                }
            });
        });
    }

    /// The chapter being read, with all its files.
    pub fn part(&self) -> &Part {
        let here = self.chapter.get();
        self.parts.iter().find(|part| part.files.contains(&here)).expect("they cover the book")
    }

    /// Whether this is the end of a chapter that was really read and has no summary yet, for who wants to be asked.
    fn wants_summary(&self) -> bool {
        let part = self.part();
        let (first, last) = (*part.files.start(), *part.files.end());
        if self.chapter.get() != last || self.asked.borrow().contains(&first) {
            return false;
        }
        let state = state::load(&state::file()).unwrap_or_default();
        if state.setting("summary") != Some(1) {
            return false;
        }
        self.close_visit();
        let key = self.key_in_state();
        if state.summaries(&key).iter().any(|s| s.chapter == first) {
            return false;
        }
        let words: usize = part.files.clone().map(|file| self.book.borrow_mut().words(file)).sum();
        let readings = stats::load(&log::file());
        let pace = stats::pace(&readings, Some(&key)).unwrap_or(stats::USUAL_PACE);
        let spent: f64 = readings.iter().filter(|r| r.book == key && part.files.contains(&r.chapter)).map(|r| r.seconds).sum();
        words >= 300 && spent >= stats::expected(words as f64, 0.0, 0.0, pace) / 4.0
    }

    /// The summary was written or skipped: on to the next chapter, if that was what it was holding.
    pub fn answered(&self) {
        let next = self.chapter.get() + 1;
        if self.waiting.take() && next < self.book.borrow().spine.len() {
            self.load(next, "");
        }
    }

    pub fn author(&self) -> String {
        self.book.borrow().author.clone()
    }

    pub fn say(self: &Rc<Self>, notice: &str) {
        self.notice.replace(notice.to_owned());
        self.show_status();
        let (weak, notice) = (Rc::downgrade(self), notice.to_owned());
        glib::timeout_add_local_once(Duration::from_secs(6), move || {
            let Some(reader) = weak.upgrade() else { return };
            if *reader.notice.borrow() == notice {
                reader.notice.take();
                reader.show_status();
            }
        });
    }

    fn close_panel(&self) {
        self.question.borrow().cancel();
        self.ending.set(false);
        self.links.take();
        self.answer.widget.set_visible(false);
        self.panel.widget.set_visible(false);
        self.layout.set_can_focus(true);
        self.focus();
    }

    fn show_contents(self: &Rc<Self>) {
        if self.loading.get() {
            return;
        }
        self.find_section(true, |reader, section| {
            let part_of = |chapter: usize| reader.parts.iter().position(|part| part.files.contains(&chapter)).unwrap_or(0);
            let mut before = None;
            let (rows, targets): (Vec<_>, Vec<_>) = reader
                .headings
                .iter()
                .map(|h| {
                    let text = glib::markup_escape_text(&h.title);
                    let part = part_of(h.chapter);
                    let row = if before.replace(part) == Some(part) {
                        Row { text: text.into(), depth: h.depth.max(1), group: Some(part), ..Row::default() }
                    } else {
                        Row { text: format!("<b>{text}</b>"), pages: Some(reader.pages(part)), group: Some(part), ..Row::default() }
                    };
                    (row, (h.chapter, target(&h.id)))
                })
                .unzip();
            // An article is a single chapter: folding it would hide everything.
            let rows = if reader.parts.len() > 1 { rows } else { rows.into_iter().map(|row| Row { group: None, ..row }).collect() };
            let current = section.unwrap_or(0);
            let head = rows.iter().position(|row| row.group.is_some() && row.group == rows.get(current).and_then(|row| row.group));
            let many = rows.iter().any(|row| row.group.is_some());
            reader.show_panel(&reader.title(), tr("This book has no contents."), rows, targets, head.unwrap_or(current));
            let words: usize = reader.survey().iter().map(|survey| survey.0).sum();
            reader.panel.set_detail(&t!("{}% of {} pages", reader.percent.get().round(), words.div_ceil(PAGE)));
            if many {
                reader.panel.set_hint(tr("square = page · enter opens · → ← sections · esc back"));
            }
        });
    }

    fn survey(&self) -> &[Arc<Survey>] {
        self.survey.get_or_init(|| {
            let mut book = self.book.borrow_mut();
            (0..book.spine.len()).map(|chapter| book.survey(chapter)).collect()
        })
    }

    /// The squares of a chapter.
    fn pages(&self, part: usize) -> Pages {
        let files = self.parts[part].files.clone();
        let survey = &self.survey()[files.clone()];
        let words = survey.iter().map(|survey| survey.0).sum::<usize>().max(1);
        let count = words.div_ceil(PAGE).clamp(1, SQUARES);
        let square = |words_before: f64| ((words_before / words as f64 * count as f64) as usize).min(count - 1);
        let mut before = 0;
        let mut figures = vec![];
        for (words, places) in survey.iter().map(|survey| &**survey) {
            figures.extend(places.iter().map(|place| square(before as f64 + place * *words as f64)));
            figures.dedup();
            before += words;
        }
        let book = self.book.borrow();
        let (start, end) = (100.0 * book.progress(*files.start(), 0.0), 100.0 * book.progress(*files.end(), 1.0));
        let through = |percent: f64| ((percent - start) / (end - start).max(1e-9)).clamp(0.0, 1.0);
        let state = state::load(&state::file()).unwrap_or_default();
        let highlights = state.highlights(&book.key).into_iter().filter(|h| files.contains(&h.chapter));
        Pages {
            count,
            read: (through(self.percent.get()) * count as f64).round() as usize,
            figures,
            highlights: highlights.map(|h| square(through(h.percent) * words as f64)).collect(),
        }
    }

    fn show_marks(&self) {
        let chapters = self.book.borrow().spine.len();
        let marks = self.marks.borrow();
        let (rows, targets) = marks
            .iter()
            .filter(|mark| mark.chapter < chapters)
            .map(|mark| {
                let text = glib::markup_escape_text(&mark.text).into();
                let row = Row { text, detail: format!("{:.0}%", mark.percent), ..Row::default() };
                (row, (mark.chapter, format!("?at={}", mark.offset)))
            })
            .unzip();
        self.show_panel(tr("Bookmarks"), tr("No bookmarks. On a page, m sets and removes one."), rows, targets, 0);
    }

    fn show_keys(&self) {
        self.layout.set_can_focus(false);
        self.targets.take();
        let mut understand = vec![("f", "notes and links on the page"), ("w", "dictionary (or double-click a word)")];
        if assistant::chosen().is_some() {
            understand.extend([("v e", "explain the passage with AI"), ("v t", "translate the passage with AI"), ("v c", "an example of the passage with AI")]);
        }
        self.panel.show_keys(tr("Keys"), tr("esc back"), &[
            ("Pages", &[("→  space", "next"), ("←", "previous"), ("shift →  shift ←", "next and previous chapter"), ("0–9", "to a tenth of the book"), ("backspace", "back to before the jump")]),
            ("Go to", &[("t", "contents, with the pages of each chapter"), ("/", "search the book"), ("b", "bookmarks"), ("d", "highlights")]),
            ("Keep", &[("m", "bookmark the page or remove it"), ("v", "pick a passage to highlight, or drag over it"), ("v y", "copy the passage"), ("r", "chapter summary")]),
            ("Understand", &understand),
            ("Appearance", &[("a", "settings"), ("+  −", "text size"), ("z", "hide the footer or show it"), ("tab", "show the reading bar"), ("s", "time and pace in this book")]),
            ("Leave", &[("esc", "home"), ("q", "quit")]),
        ]);
    }

    fn toggle_mark(self: &Rc<Self>) {
        if self.loading.get() {
            return;
        }
        let chapter = self.chapter.get();
        let page = self.page.borrow().clone();
        let mut marks = self.marks.borrow().clone();
        let count = marks.len();
        marks.retain(|m| m.chapter != chapter || !(page.start..page.end).contains(&m.offset));
        if marks.len() == count {
            marks.push(Mark { chapter, offset: page.start, percent: page.percent, text: page.text });
            marks.sort_by_key(|m| (m.chapter, m.offset));
        }
        match state::save_marks(&state::file(), &self.book.borrow().key, &marks) {
            Ok(()) => {
                self.marks.replace(marks);
                self.show_status();
            }
            Err(e) => self.say(&t!("I couldn't save the bookmark: {}", e)),
        }
    }

    fn search(self: &Rc<Self>, words: &str) {
        if words.trim().is_empty() || self.loading.get() {
            return;
        }
        let chapters: Vec<Value> = {
            let mut book = self.book.borrow_mut();
            (0..book.spine.len())
                .filter_map(|chapter| {
                    let path = book.spine[chapter].clone();
                    let (data, mime) = book.resource(&path).ok()?;
                    let text = String::from_utf8_lossy(&data);
                    let known = ["application/xhtml+xml", "text/html"].contains(&mime.as_str());
                    known.then(|| serde_json::json!([chapter, mime, text.trim_start_matches('\u{feff}')]))
                })
                .collect()
        };
        let script = format!("folha.search({}, {}, {MAX_HITS})", Value::from(chapters), Value::from(words));
        let reader = self.clone();
        self.run(&script, move |hits| {
            let hits: Vec<(usize, f64, u64, u64, String, String, String)> =
                hits.and_then(|hits| serde_json::from_str(&hits).ok()).unwrap_or_default();
            let (rows, targets) = hits
                .into_iter()
                .map(|(chapter, fraction, at, len, before, hit, after)| {
                    let [before, hit, after] = [before, hit, after].map(|t| glib::markup_escape_text(&t));
                    let row = Row {
                        text: format!("{before}<b><u>{hit}</u></b>{after}"),
                        detail: format!("{:.0}%", 100.0 * reader.book.borrow().progress(chapter, fraction)),
                        ..Row::default()
                    };
                    (row, (chapter, format!("?at={at}&len={len}")))
                })
                .unzip();
            reader.targets.replace(targets);
            reader.panel.show_results(rows, MAX_HITS);
        });
    }

    fn message(self: &Rc<Self>, message: &Value) {
        let path = book_path(message["path"].as_str().unwrap_or_default());
        // A page we already left may still have something to say, even one of another book with the same names.
        if !self.owns(message["from"].as_str().unwrap_or_default()) || self.book.borrow().spine[self.chapter.get()] != path {
            return;
        }
        if let Some(step) = message["turn"].as_i64() {
            let last = self.book.borrow().spine.len() - 1;
            match self.chapter.get() {
                _ if step > 0 && self.wants_summary() => {
                    self.asked.borrow_mut().insert(*self.part().files.start());
                    self.waiting.set(true);
                    (self.ask)(Ask::Summary);
                }
                chapter if step > 0 && chapter < last => self.load(chapter + 1, ""),
                _ if step > 0 => self.show_end(),
                chapter if step < 0 && chapter > 0 => self.load(chapter - 1, "?at=end"),
                _ => {}
            }
        } else if let Some(link) = message["link"].as_str() {
            if message["note"] == true { self.show_links(Some(link)) } else { self.follow(link) }
        } else if let Some(at) = message["at"].as_array() {
            self.chosen_at.set(Some(std::array::from_fn(|i| at.get(i).and_then(Value::as_f64).unwrap_or(0.0) as i32)));
            self.show_menu();
        } else if let Some(picked) = message["picked"].as_bool() {
            // With a sheet open, the keys are for it.
            self.choosing.set(picked && !self.panel.is_open() && !self.answer.is_open());
            self.show_status();
        } else if let Some(word) = message["word"].as_str() {
            self.show_dictionary(word);
        } else if let (Some(page), Some(pages)) = (message["page"].as_u64(), message["pages"].as_u64()) {
            let fresh = message["fresh"] == true;
            if self.loading.get() && !fresh {
                // The page on its way out, laid out once more.
                return;
            }
            self.loading.set(false);
            self.late.set_visible(false);
            self.view.set_opacity(1.0);
            let number = |field: &str| message[field].as_u64().unwrap_or(0);
            let here = Page {
                number: page,
                offset: number("offset"),
                start: number("start"),
                end: number("end"),
                percent: 0.0,
                text: message["text"].as_str().unwrap_or_default().to_owned(),
                ahead: message["ahead"].as_str().unwrap_or_default().to_owned(),
                status: String::new(),
                section: String::new(),
            };
            let percent = 100.0 * self.book.borrow().progress(self.chapter.get(), (page + 1) as f64 / pages.max(1) as f64);
            self.log_page(&here, &message["amount"], percent);
            if fresh || self.pace.get().is_none() {
                self.pace.set(stats::pace(&stats::load(&log::file()), Some(&self.key_in_state())));
            }
            let amount = |kind: &str| message["left"][kind].as_f64().unwrap_or(0.0);
            let left = self.pace.get().map(|pace| stats::expected(amount("words"), amount("code"), amount("figures"), pace));
            self.arrived(page, pages.max(1), here, percent, left);
            if fresh {
                self.paint();
            }
        }
    }

    /// Runs the clock only with the page in front of the reader: window in use and no panel over it.
    pub fn run_clock(&self) {
        let window = self.widget.root().and_downcast::<gtk::Window>();
        let clear = self.layout.can_focus() && self.widget.parent().is_some_and(|stack| stack.can_focus());
        self.clock.borrow_mut().run(clear && window.is_some_and(|window| window.is_active()));
    }

    fn log_page(&self, here: &Page, amount: &Value, percent: f64) {
        let place = serde_json::json!([self.chapter.get(), here.offset]);
        let same = self.visit.borrow().as_ref().is_some_and(|visit| visit["place"] == place);
        if !same {
            self.close_visit();
        }
        // The same place laid out again is still one visit, with another amount of text.
        let book = self.book.borrow();
        self.visit.replace(Some(serde_json::json!({
            "book": book.key, "title": book.title, "place": place, "from": here.start, "to": amount["to"],
            "words": amount["words"], "code": amount["code"], "figures": amount["figures"],
            "percent": (percent * 10.0).round() / 10.0,
        })));
        self.run_clock();
    }

    /// Writes down the time spent on the page. Less than a second is only passing by.
    pub fn close_visit(&self) {
        let seconds = self.clock.borrow_mut().take().as_secs_f64();
        let Some(mut visit) = self.visit.take().filter(|_| seconds >= 1.0) else { return };
        visit["at"] = state::now().into();
        visit["seconds"] = ((seconds * 10.0).round() / 10.0).into();
        if let Err(e) = log::append(&log::file(), &visit) {
            eprintln!("folha: couldn't log the reading time: {e}");
        }
    }

    fn arrived(self: &Rc<Self>, page: u64, pages: u64, mut here: Page, percent: f64, left: Option<f64>) {
        let book = self.book.borrow();
        let chapter = self.chapter.get();
        here.percent = percent;
        self.time_left.set(left);
        here.status = format!("{}/{pages} · {percent:.0}%", page + 1);
        here.section = self.page.borrow().section.clone();
        if let Err(e) = state::save(&state::file(), &self.path, &book.key, chapter, here.offset, percent) {
            here.status = t!("I couldn't save your place: {}", e);
        }
        self.page.replace(here);
        self.percent.set(percent);
        self.ruler.queue_draw();
        self.show_status();
        self.find_section(true, |reader, section| {
            let title = section.map(|i| reader.headings[i].title.clone()).unwrap_or_default();
            reader.page.borrow_mut().section = title;
            reader.show_status();
        });
    }

    pub fn page_text(&self) -> String {
        self.page.borrow().ahead.clone()
    }

    pub fn show_status(&self) {
        let page = self.page.borrow();
        let chapter = self.chapter.get();
        let marked =
            self.marks.borrow().iter().any(|m| m.chapter == chapter && (page.start..page.end).contains(&m.offset));
        self.ribbon.set_visible(marked);
        // It keeps its room, or the text would move.
        let telling = self.choosing.get() || !self.notice.borrow().is_empty();
        let shown = !self.clean.get() || telling || self.peek.get().is_some();
        let bar = !telling && (self.wanted.get() == Bar::Always || self.peek.get().is_some());
        let opacity = if shown { 1.0 } else { 0.0 };
        self.ruler.set_opacity(opacity);
        self.footer.set_opacity(opacity);
        // Out of sight, a click there does nothing.
        self.footer.set_can_target(shown);
        // The place can't be clicked.
        let keys = bar || self.choosing.get();
        self.bar.set_visible(keys);
        self.place.set_visible(!keys);
        self.show_menu();
        self.status.set_text(&page.status);
        self.left.set_visible(!keys);
        self.left.set_text(&self.time_left.get().map_or(String::new(), |left| t!("~{} left", stats::duration(left.max(60.0)))));
        // The padding, the space between the two, and the numbers with the unseen arrow beside them.
        let end = self.status.parent();
        let room = || self.layout.width() - 48 - 28 - end.as_ref().map_or(0, |end| end.measure(gtk::Orientation::Horizontal, -1).1);
        let fits = |text: &str| self.bar.create_pango_layout(Some(text)).pixel_size().0 <= room();
        if self.choosing.get() {
            self.status.set_text("");
            let moves = tr("↑ ↓ choose · shift ↑ ↓ extend · esc back");
            self.bar.set_markup(&hint(&if self.chosen_at.get().is_some() {
                moves.to_owned()
            } else {
                fit(&format!("{} · {moves}", passage_keys()), EXTRA_CHOOSING[usize::from(assistant::chosen().is_none())], fits)
            }));
        } else if !self.notice.borrow().is_empty() {
            self.place.set_text(&self.notice.borrow());
        } else if page.section.is_empty() {
            self.place.set_text(&self.book.borrow().title);
        } else {
            self.place.set_text(&page.section);
        }
        if bar {
            self.bar.set_markup(&hint(&fit(tr("t contents · / search · v highlight · w dictionary · f notes · m bookmark · r summary · a settings · ? keys · esc back"), &EXTRA, fits)));
        }
    }

    fn follow(&self, link: &str) {
        if let Some(rest) = link.strip_prefix(&self.address) {
            let (path, id) = rest.split_once('#').unwrap_or((rest, ""));
            let path = book_path(path);
            let chapter = self.book.borrow().spine.iter().position(|p| *p == path);
            if let Some(chapter) = chapter {
                self.jump(chapter, &target(&book_path(id)));
            }
        } else if ["https:", "http:", "mailto:"].iter().any(|scheme| link.starts_with(scheme)) {
            gtk::UriLauncher::new(link).launch(gtk::Window::NONE, gio::Cancellable::NONE, |_| {});
        }
    }
}

/// The query for an element, or for the start of the file.
fn target(id: &str) -> String {
    if id.is_empty() { "?at=0".into() } else { format!("?id={}", escape(id)) }
}

fn escape(text: &str) -> glib::GString {
    glib::Uri::escape_string(text, None, false)
}

/// From the path of a `folha://` address to the path inside the zip.
fn book_path(path: &str) -> String {
    let path = path.trim_start_matches('/');
    glib::Uri::unescape_string(path, None).map_or_else(|| path.to_owned(), Into::into)
}

thread_local! {
    /// The reader the web view works for.
    static OPEN: RefCell<Weak<Reader>> = RefCell::default();
    /// How many books were opened so far.
    static OPENED: Cell<usize> = const { Cell::new(0) };
    /// One for the whole app: WebKit leaves the pages of a second one with no size, and so blank.
    static VIEW: WebView = web_view();
}

/// Makes the books' web view, so that no other becomes the first one.
pub fn prepare() {
    VIEW.with(|_| ());
}

fn open_reader() -> Option<Rc<Reader>> {
    OPEN.with_borrow(Weak::upgrade)
}

fn web_view() -> WebView {
    let context = WebContext::new();
    context.register_uri_scheme("folha", |request| {
        let path = book_path(&request.path().unwrap_or_default());
        // A book can name the address of the next one, and what it got there would be kept as that book's.
        let ours = open_reader().filter(|reader| request.uri().is_some_and(|uri| reader.owns(&uri)));
        let file = ours.ok_or(tr("no book is open").into());
        match file.and_then(|reader| reader.book.borrow_mut().resource(&path)) {
            Ok((data, mime)) => {
                let size = data.len() as i64;
                let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(data));
                request.finish(&stream, size, Some(&mime));
            }
            Err(e) => request.finish_error(&mut glib::Error::new(gio::IOErrorEnum::NotFound, &e)),
        }
    });

    let settings = webkit6::Settings::builder().enable_javascript_markup(false).build();
    // The policy doesn't cover <link rel="preconnect">, that tells a server when the book is opened.
    for feature in webkit6::Settings::all_features().iter().flat_map(|all| (0..all.length()).filter_map(|i| all.get(i))) {
        if feature.identifier().is_some_and(|name| name == "LinkPreconnect") {
            settings.set_feature_enabled(&feature, false);
        }
    }
    let view = WebView::builder()
        .web_context(&context)
        .network_session(&NetworkSession::new_ephemeral())
        .settings(&settings)
        .default_content_security_policy(POLICY)
        .vexpand(true)
        .build();
    let content = view.user_content_manager().expect("a web view always has one");
    content.register_script_message_handler("folha", Some(WORLD));
    content.add_script(&UserScript::for_world(
        include_str!("reader.js"),
        UserContentInjectedFrames::TopFrame,
        UserScriptInjectionTime::End,
        WORLD,
        &[],
        &[],
    ));
    content.connect_script_message_received(Some("folha"), |_, value| {
        if let (Some(reader), Ok(value)) = (open_reader(), serde_json::from_str(&value.to_str())) {
            reader.message(&value);
        }
    });
    view.connect_load_failed(|_, _, _, error| {
        // Asking for another chapter cancels the previous one; that isn't a failure.
        if let Some(reader) = open_reader().filter(|_| !error.matches(webkit6::NetworkError::Cancelled)) {
            reader.loading.set(false);
            reader.status.set_text(&t!("I couldn't open the chapter: {}", error.message()));
        }
        true
    });
    view.connect_web_process_terminated(|_, _| {
        if let Some(reader) = open_reader() {
            reader.loading.set(false);
            reader.status.set_text(tr("the reader crashed in this chapter; close it and open it again"));
        }
    });
    view.connect_context_menu(|_, _, _| true);
    view.connect_decide_policy(|_, decision, kind| {
        let navigation = decision.downcast_ref::<webkit6::NavigationPolicyDecision>();
        let uri = navigation
            .and_then(|n| n.navigation_action())
            .and_then(|action| action.request())
            .and_then(|request| request.uri());
        let ours = uri.zip(open_reader()).is_some_and(|(uri, reader)| reader.owns(&uri));
        if kind == PolicyDecisionType::Response || (kind == PolicyDecisionType::NavigationAction && ours) {
            return false;
        }
        decision.ignore();
        true
    });
    view
}

fn dress(view: &WebView, theme: &Theme, settings: &Settings) {
    if let Ok(color) = gdk::RGBA::parse(&theme.background) {
        view.set_background_color(&color);
    }
    let content = view.user_content_manager().expect("a web view always has one");
    content.remove_all_style_sheets();
    content.add_style_sheet(&UserStyleSheet::new(
        &(settings.css() + &theme.page_css()),
        UserContentInjectedFrames::AllFrames,
        UserStyleLevel::User,
        &[],
        &[],
    ));
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_narrow_bar_keeps_the_essential() {
        let bar = "t contents · / search · v highlight · w dictionary · f notes · m bookmark · r summary · a settings · ? keys · esc back";
        assert_eq!(super::fit(bar, &super::EXTRA, |_| true), bar);
        assert_eq!(super::fit(bar, &super::EXTRA, |text| text.len() < 60), "t contents · / search · v highlight · ? keys · esc back");
        assert_eq!(super::fit(bar, &super::EXTRA, |_| false), "t contents · v highlight · ? keys · esc back");
        let choosing = "enter highlights · n note · y copies · ↑ ↓ choose · shift ↑ ↓ extend · esc back";
        assert_eq!(super::fit(choosing, super::EXTRA_CHOOSING[1], |_| false), "enter highlights · shift ↑ ↓ extend · esc back");
    }
}
