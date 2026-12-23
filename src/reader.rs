use std::{cell::{Cell, RefCell}, path::{Path, PathBuf}, rc::Rc};

use gtk4::{self as gtk, gdk, gio, glib, prelude::*};
use serde_json::Value;
use webkit6::{NetworkSession, PolicyDecisionType, UserContentInjectedFrames, UserScript,
    UserScriptInjectionTime, UserStyleLevel, UserStyleSheet, WebContext, WebView, prelude::*};

use crate::{epub::Epub, state, theme::Theme};

const WORLD: &str = "folha";
/// Books get their own files and nothing else: no scripts, no network.
const POLICY: &str = "default-src 'none'; img-src folha: data:; font-src folha: data:; \
    style-src folha: data: 'unsafe-inline'; media-src folha: data:";

pub struct Reader {
    path: PathBuf,
    book: Rc<RefCell<Epub>>,
    view: WebView,
    status: gtk::Label,
    pub widget: gtk::Box,
    chapter: Cell<usize>,
    /// Between asking for a chapter and hearing back from it.
    loading: Cell<bool>,
}

impl Reader {
    pub fn open(path: &Path, theme: &Theme) -> Result<Rc<Self>, String> {
        let book = Rc::new(RefCell::new(Epub::open(path)?));
        let view = web_view(&book, theme);
        let status = gtk::Label::builder().xalign(1.0).css_classes(["status"]).build();
        status.set_ellipsize(gtk::pango::EllipsizeMode::Start);
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.append(&view);
        widget.append(&status);

        let saved = state::load(&state::file()).unwrap_or_default().position(&book.borrow().key);
        let reader = Rc::new(Reader {
            path: std::path::absolute(path).unwrap_or_else(|_| path.to_owned()),
            book,
            view: view.clone(),
            status,
            widget,
            chapter: Cell::new(0),
            loading: Cell::new(false),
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

    pub fn turn(&self, step: i32) {
        if !self.loading.get() {
            let script = format!("folha.turn({step})");
            self.view.evaluate_javascript(&script, Some(WORLD), None, gio::Cancellable::NONE, |_| {});
        }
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
            self.arrived(page, pages.max(1), message["offset"].as_u64().unwrap_or(0));
        }
    }

    fn arrived(&self, page: u64, pages: u64, offset: u64) {
        let book = self.book.borrow();
        let chapter = self.chapter.get();
        let percent = 100.0 * book.progress(chapter, (page + 1) as f64 / pages as f64);
        let mut status = format!("{} · {}/{pages} · {percent:.0}%", book.title, page + 1);
        if let Err(e) = state::save(&state::file(), &self.path, &book.key, chapter, offset, percent) {
            status = format!("não consegui salvar a posição: {e}");
        }
        self.status.set_text(&status);
    }

    fn follow(&self, link: &str) {
        if let Some(rest) = link.strip_prefix("folha://book") {
            let (path, id) = rest.split_once('#').unwrap_or((rest, ""));
            let path = book_path(path);
            let chapter = self.book.borrow().spine.iter().position(|p| *p == path);
            if let Some(chapter) = chapter {
                let id = glib::Uri::escape_string(&book_path(id), None, false);
                self.load(chapter, &if id.is_empty() { String::new() } else { format!("?id={id}") });
            }
        } else if ["https:", "http:", "mailto:"].iter().any(|scheme| link.starts_with(scheme)) {
            gtk::UriLauncher::new(link).launch(gtk::Window::NONE, gio::Cancellable::NONE, |_| {});
        }
    }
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
