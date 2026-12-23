use std::{cell::{Cell, RefCell}, path::{Path, PathBuf}, rc::Rc};

use gtk4::{self as gtk, gdk, gio, glib, prelude::*};
use serde_json::Value;
use webkit6::{NetworkSession, PolicyDecisionType, UserContentInjectedFrames, UserScript,
    UserScriptInjectionTime, UserStyleLevel, UserStyleSheet, WebContext, WebView, prelude::*};

use crate::{epub::Epub, panel::{Panel, Row}, state::{self, Mark}, theme::Theme};

/// More than this and the search words are too common to help.
const MAX_HITS: usize = 300;
const WORLD: &str = "folha";
/// Books get their own files and nothing else: no scripts, no network.
const POLICY: &str = "default-src 'none'; img-src folha: data:; font-src folha: data:; \
    style-src folha: data: 'unsafe-inline'; media-src folha: data:";

/// The page on screen, in offsets into the chapter's text.
#[derive(Clone, Default)]
struct Page {
    offset: u64,
    start: u64,
    end: u64,
    percent: f64,
    text: String,
    status: String,
}

pub struct Reader {
    path: PathBuf,
    book: Rc<RefCell<Epub>>,
    view: WebView,
    status: gtk::Label,
    /// The view and its status line, under the panel.
    layout: gtk::Box,
    panel: Panel,
    pub widget: gtk::Overlay,
    chapter: Cell<usize>,
    /// Between asking for a chapter and hearing back from it.
    loading: Cell<bool>,
    page: RefCell<Page>,
    marks: RefCell<Vec<Mark>>,
    /// Chapters and offsets to return to after a jump.
    trail: RefCell<Vec<(usize, u64)>>,
}

impl Reader {
    pub fn open(path: &Path, theme: &Theme) -> Result<Rc<Self>, String> {
        let book = Rc::new(RefCell::new(Epub::open(path)?));
        let view = web_view(&book, theme);
        let status = gtk::Label::builder().xalign(1.0).hexpand(true).build();
        status.set_ellipsize(gtk::pango::EllipsizeMode::Start);
        let footer = gtk::Box::builder().spacing(16).css_classes(["status"]).build();
        footer.append(&gtk::Label::new(Some("? teclas")));
        footer.append(&status);
        let layout = gtk::Box::new(gtk::Orientation::Vertical, 0);
        layout.append(&view);
        layout.append(&footer);
        let panel = Panel::new();
        let widget = gtk::Overlay::builder().child(&layout).build();
        widget.add_overlay(&panel.widget);

        let state = state::load(&state::file()).unwrap_or_default();
        let saved = state.position(&book.borrow().key);
        let marks = state.marks(&book.borrow().key);
        let reader = Rc::new(Reader {
            path: std::path::absolute(path).unwrap_or_else(|_| path.to_owned()),
            book,
            view: view.clone(),
            status,
            layout,
            panel,
            widget,
            chapter: Cell::new(0),
            loading: Cell::new(false),
            page: RefCell::default(),
            marks: RefCell::new(marks),
            trail: RefCell::default(),
        });
        let content = view.user_content_manager().expect("a web view always has one");
        let weak = Rc::downgrade(&reader);
        content.connect_script_message_received(Some("folha"), move |_, value| {
            if let (Some(reader), Ok(value)) = (weak.upgrade(), serde_json::from_str(&value.to_str())) {
                reader.message(&value);
            }
        });
        let weak = Rc::downgrade(&reader);
        view.connect_load_failed(move |_, _, _, error| {
            // Asking for another chapter cancels the previous one; that isn't a failure.
            if let Some(reader) = weak.upgrade().filter(|_| !error.matches(webkit6::NetworkError::Cancelled)) {
                reader.loading.set(false);
                reader.status.set_text(&format!("não consegui abrir o capítulo: {}", error.message()));
            }
            true
        });
        let weak = Rc::downgrade(&reader);
        view.connect_web_process_terminated(move |_, _| {
            if let Some(reader) = weak.upgrade() {
                reader.loading.set(false);
                reader.status.set_text("o leitor travou neste capítulo; feche e abra de novo");
            }
        });

        let weak = Rc::downgrade(&reader);
        reader.panel.connect_chosen(move |chapter, target| {
            if let Some(reader) = weak.upgrade() {
                reader.close_panel();
                reader.jump(chapter, target);
            }
        });
        let weak = Rc::downgrade(&reader);
        reader.panel.connect_search(move |words| {
            weak.upgrade().inspect(|reader| reader.search(words));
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

    pub fn dress(&self, theme: &Theme) {
        dress(&self.view, theme);
    }

    /// `target` is the query: `?at=…`, `?id=…`, or nothing. Never a `#id`, which WebKit would scroll to.
    fn load(&self, chapter: usize, target: &str) {
        self.chapter.set(chapter);
        self.loading.set(true);
        let path = glib::Uri::escape_string(&self.book.borrow().spine[chapter], Some("/"), false);
        self.view.load_uri(&format!("folha://book/{path}{target}"));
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
    fn jump(&self, chapter: usize, target: &str) {
        self.trail.borrow_mut().push((self.chapter.get(), self.page.borrow().offset));
        self.go(chapter, target);
    }

    fn back(&self) {
        let last = self.trail.borrow_mut().pop();
        if let Some((chapter, offset)) = last {
            self.go(chapter, &format!("?at={offset}"));
        }
    }

    /// Whether the key was handled here, or must reach the focused widget; `None` leaves it to the app.
    pub fn key(self: &Rc<Self>, key: gdk::Key, shift: bool) -> Option<bool> {
        use gdk::Key;
        if self.panel.widget.is_visible() {
            if key == Key::Escape {
                self.close_panel();
                return Some(true);
            }
            return self.panel.key(key);
        }
        match key {
            Key::space if shift => self.turn(-1),
            Key::j | Key::l | Key::space | Key::Down | Key::Right | Key::Page_Down => self.turn(1),
            Key::k | Key::h | Key::Up | Key::Left | Key::Page_Up => self.turn(-1),
            Key::BackSpace => self.back(),
            Key::t => self.show_contents(),
            Key::slash => {
                self.layout.set_can_focus(false);
                self.panel.show_search();
            }
            Key::m => self.toggle_mark(),
            Key::b => self.show_marks(),
            Key::question => self.show_keys(),
            _ => return None,
        }
        Some(true)
    }

    fn show_panel(&self, name: &str, nothing: &str, rows: Vec<Row>, selected: usize) {
        // Otherwise the selection could walk into the page underneath.
        self.layout.set_can_focus(false);
        self.panel.show(name, nothing, rows, selected);
    }

    fn close_panel(&self) {
        self.panel.widget.set_visible(false);
        self.layout.set_can_focus(true);
        self.focus();
    }

    fn show_contents(self: &Rc<Self>) {
        if self.loading.get() {
            return;
        }
        let headings = self.book.borrow_mut().contents();
        let current = self.chapter.get();
        let ids: Vec<_> = headings.iter().filter(|h| h.chapter == current).map(|h| h.id.as_str()).collect();
        let script = format!("folha.reached({})", Value::from(ids));
        let reader = self.clone();
        self.run(&script, move |reached| {
            // The heading we are under: all those of earlier chapters, plus the ones reached in this one.
            let reached = reached.and_then(|n| n.parse().ok()).unwrap_or(0);
            let before = headings.iter().filter(|h| h.chapter < current).count();
            let rows = headings
                .into_iter()
                .map(|h| {
                    let id = escape(&h.id);
                    let target = if id.is_empty() { "?at=0".into() } else { format!("?id={id}") };
                    let text = glib::markup_escape_text(&h.title).into();
                    Row { text, detail: String::new(), depth: h.depth, target: Some((h.chapter, target)) }
                })
                .collect();
            let selected = (before + reached).saturating_sub(1);
            reader.show_panel("sumário", "Este livro não tem sumário.", rows, selected);
        });
    }

    fn show_marks(&self) {
        let book = self.book.borrow();
        let marks = self.marks.borrow();
        let row = |mark: &Mark| Row {
            text: glib::markup_escape_text(&mark.text).into(),
            detail: format!("{:.0}%", mark.percent),
            depth: 0,
            target: (mark.chapter < book.spine.len()).then(|| (mark.chapter, format!("?at={}", mark.offset))),
        };
        self.show_panel("marcadores", "Nenhum marcador. Na página, m marca e desmarca.", marks.iter().map(row).collect(), 0);
    }

    fn show_keys(&self) {
        let keys = [
            ("j  espaço", "próxima página"),
            ("k", "página anterior"),
            ("t", "sumário"),
            ("/", "buscar no livro"),
            ("m", "marcar ou desmarcar a página"),
            ("b", "marcadores"),
            ("backspace", "voltar para antes do salto"),
            ("esc", "tela inicial"),
            ("q", "sair"),
        ];
        let row = |(key, action): (&str, &str)| Row {
            text: format!("{key:<12}{action}"),
            detail: String::new(),
            depth: 0,
            target: None,
        };
        self.show_panel("teclas", "", keys.into_iter().map(row).collect(), 0);
    }

    fn toggle_mark(&self) {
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
            Err(e) => self.status.set_text(&format!("não consegui salvar o marcador: {e}")),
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
            let rows = hits
                .into_iter()
                .map(|(chapter, fraction, at, len, before, hit, after)| {
                    let [before, hit, after] = [before, hit, after].map(|t| glib::markup_escape_text(&t));
                    Row {
                        text: format!("{before}<b><u>{hit}</u></b>{after}"),
                        detail: format!("{:.0}%", 100.0 * reader.book.borrow().progress(chapter, fraction)),
                        depth: 0,
                        target: Some((chapter, format!("?at={at}&len={len}"))),
                    }
                })
                .collect();
            reader.panel.show_results(rows, MAX_HITS);
        });
    }

    fn message(&self, message: &Value) {
        let path = book_path(message["path"].as_str().unwrap_or_default());
        // A page we already left may still have something to say.
        if self.book.borrow().spine[self.chapter.get()] != path {
            return;
        }
        if let Some(step) = message["turn"].as_i64() {
            let last = self.book.borrow().spine.len() - 1;
            match self.chapter.get() {
                chapter if step > 0 && chapter < last => self.load(chapter + 1, ""),
                chapter if step < 0 && chapter > 0 => self.load(chapter - 1, "?at=end"),
                _ => {}
            }
        } else if let Some(link) = message["link"].as_str() {
            self.follow(link);
        } else if let (Some(page), Some(pages)) = (message["page"].as_u64(), message["pages"].as_u64()) {
            self.loading.set(false);
            let number = |field: &str| message[field].as_u64().unwrap_or(0);
            let here = Page {
                offset: number("offset"),
                start: number("start"),
                end: number("end"),
                percent: 0.0,
                text: message["text"].as_str().unwrap_or_default().to_owned(),
                status: String::new(),
            };
            self.arrived(page, pages.max(1), here);
        }
    }

    fn arrived(&self, page: u64, pages: u64, mut here: Page) {
        let book = self.book.borrow();
        let chapter = self.chapter.get();
        let percent = 100.0 * book.progress(chapter, (page + 1) as f64 / pages as f64);
        here.percent = percent;
        here.status = format!("{} · {}/{pages} · {percent:.0}%", book.title, page + 1);
        if let Err(e) = state::save(&state::file(), &self.path, &book.key, chapter, here.offset, percent) {
            here.status = format!("não consegui salvar a posição: {e}");
        }
        self.page.replace(here);
        self.show_status();
    }

    fn show_status(&self) {
        let page = self.page.borrow();
        let chapter = self.chapter.get();
        let marked =
            self.marks.borrow().iter().any(|m| m.chapter == chapter && (page.start..page.end).contains(&m.offset));
        self.status.set_text(&format!("{}{}", if marked { "marcada · " } else { "" }, page.status));
    }

    fn follow(&self, link: &str) {
        if let Some(rest) = link.strip_prefix("folha://book") {
            let (path, id) = rest.split_once('#').unwrap_or((rest, ""));
            let path = book_path(path);
            let chapter = self.book.borrow().spine.iter().position(|p| *p == path);
            if let Some(chapter) = chapter {
                let id = escape(&book_path(id));
                self.jump(chapter, &if id.is_empty() { "?at=0".into() } else { format!("?id={id}") });
            }
        } else if ["https:", "http:", "mailto:"].iter().any(|scheme| link.starts_with(scheme)) {
            gtk::UriLauncher::new(link).launch(gtk::Window::NONE, gio::Cancellable::NONE, |_| {});
        }
    }
}

fn escape(text: &str) -> glib::GString {
    glib::Uri::escape_string(text, None, false)
}

/// From the path of a `folha://` address to the path inside the zip.
fn book_path(path: &str) -> String {
    let path = path.trim_start_matches('/');
    glib::Uri::unescape_string(path, None).map_or_else(|| path.to_owned(), Into::into)
}

fn web_view(book: &Rc<RefCell<Epub>>, theme: &Theme) -> WebView {
    let context = WebContext::new();
    let book = book.clone();
    context.register_uri_scheme("folha", move |request| {
        let path = book_path(&request.path().unwrap_or_default());
        match book.borrow_mut().resource(&path) {
            Ok((data, mime)) => {
                let size = data.len() as i64;
                let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from_owned(data));
                request.finish(&stream, size, Some(&mime));
            }
            Err(e) => request.finish_error(&mut glib::Error::new(gio::IOErrorEnum::NotFound, &e)),
        }
    });

    let settings = webkit6::Settings::builder().enable_javascript_markup(false).build();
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
    dress(&view, theme);
    view.connect_context_menu(|_, _, _| true);
    view.connect_decide_policy(|_, decision, kind| {
        let navigation = decision.downcast_ref::<webkit6::NavigationPolicyDecision>();
        let uri = navigation
            .and_then(|n| n.navigation_action())
            .and_then(|action| action.request())
            .and_then(|request| request.uri());
        let ours = uri.is_some_and(|uri| uri.starts_with("folha://book/"));
        if kind == PolicyDecisionType::Response || (kind == PolicyDecisionType::NavigationAction && ours) {
            return false;
        }
        decision.ignore();
        true
    });
    view
}

fn dress(view: &WebView, theme: &Theme) {
    if let Ok(color) = gdk::RGBA::parse(&theme.background) {
        view.set_background_color(&color);
    }
    let content = view.user_content_manager().expect("a web view always has one");
    content.remove_all_style_sheets();
    content.add_style_sheet(&UserStyleSheet::new(
        &theme.page_css(),
        UserContentInjectedFrames::AllFrames,
        UserStyleLevel::User,
        &[],
        &[],
    ));
}
