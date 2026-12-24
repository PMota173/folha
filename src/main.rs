#[macro_use]
mod lang;
mod app;
mod article;
mod assistant;
mod card;
mod confirm;
mod dictionary;
mod dither;
mod epub;
mod form;
mod home;
mod library;
mod log;
mod markdown;
mod panel;
mod pen;
mod poster;
mod quotes;
mod reader;
mod report;
mod ruler;
mod settings;
mod shelf;
mod state;
mod stats;
mod theme;
mod time;
mod vault;

use std::{cell::{Cell, RefCell}, rc::Rc, time::Duration};

use app::App;
use gtk4::{self as gtk, gdk, gio, glib, prelude::*};
use theme::Theme;

const APP_ID: &str = "dev.pmota.folha";

/// Colors the window now and again whenever the Omarchy theme changes.
fn follow_theme(gtk_app: &gtk::Application, current: Rc<RefCell<Option<Rc<App>>>>) {
    let provider = gtk::CssProvider::new();
    pen::set_theme(&Theme::load());
    provider.load_from_string(&Theme::load().window_css());
    // Above the user's gtk.css, where Omarchy asks for a blur that terminals don't have.
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(&display, &provider, gtk::STYLE_PROVIDER_PRIORITY_USER + 1);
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
            pen::set_theme(&Theme::load());
            provider.load_from_string(&Theme::load().window_css());
            if let Some(app) = &*current.borrow() {
                app.theme_changed();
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
