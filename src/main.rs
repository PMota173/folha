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
mod notes;
mod options;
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
mod themes;
mod time;
mod welcome;

use std::{cell::{Cell, RefCell}, rc::Rc, time::Duration};

use app::App;
use gtk4::{self as gtk, gio, glib, prelude::*};

const APP_ID: &str = "io.github.pmota173.folha";

/// Colors the window now and again whenever the theme in use changes: Omarchy's, the system's or the reader's own.
fn follow_theme(gtk_app: &gtk::Application, current: Rc<RefCell<Option<Rc<App>>>>) {
    theme::set_dark(gtk::Settings::default().is_some_and(|settings| settings.is_gtk_application_prefer_dark_theme()));
    theme::restore();
    theme::paint();
    let pending = Rc::new(Cell::new(false));
    let changed = Rc::new(move || {
        // One switch fires many events; read the theme once they settle.
        if pending.replace(true) {
            return;
        }
        let (pending, current) = (pending.clone(), current.clone());
        glib::timeout_add_local_once(Duration::from_millis(200), move || {
            pending.set(false);
            theme::paint();
            if let Some(app) = &*current.borrow() {
                app.theme_changed();
            }
        });
    });
    let monitors = [
        watch_omarchy(gio::File::for_path(theme::omarchy()), changed.clone()),
        watch_file(&gio::File::for_path(theme::own()), changed.clone()),
    ];
    glib::spawn_future_local(follow_system(changed));
    // The monitors stop when dropped, so they live as long as the app.
    gtk_app.connect_shutdown(move |_| monitors.iter().flatten().for_each(|monitor| {
        monitor.cancel();
    }));
}

fn watch_file(file: &gio::File, changed: Rc<impl Fn() + 'static>) -> Option<gio::FileMonitor> {
    let monitor = file.monitor_file(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE).ok()?;
    monitor.connect_changed(move |_, _, _, _| changed());
    Some(monitor)
}

/// An edit changes colors.toml. A switch replaces its whole folder, so watch the new file too.
fn watch_omarchy(colors: gio::File, changed: Rc<impl Fn() + 'static>) -> Option<gio::FileMonitor> {
    let folder = colors.parent()?;
    let current = folder.parent()?.monitor_directory(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE).ok()?;
    let palette = Cell::new(watch_file(&colors, changed.clone()));
    current.connect_changed(move |_, file, _, event| {
        if !file.equal(&folder) || !matches!(event, gio::FileMonitorEvent::Created | gio::FileMonitorEvent::Deleted) {
            return;
        }
        // Drop the old one first: GIO would reuse its watch, still on the old folder.
        palette.set(None);
        palette.set(watch_file(&colors, changed.clone()));
        changed();
    });
    Some(current)
}

/// Asks the desktop whether it is in dark mode, and hears when that changes. GNOME, KDE and others answer.
async fn follow_system(changed: Rc<impl Fn() + 'static>) {
    const WHAT: (&str, &str) = ("org.freedesktop.appearance", "color-scheme");
    fn is_dark(answer: glib::Variant) -> bool {
        let mut value = answer;
        while value.is_type(glib::VariantTy::VARIANT) {
            value = value.child_value(0);
        }
        value.get::<u32>() == Some(1)
    }
    let portal = gio::DBusProxy::for_bus_future(
        gio::BusType::Session, gio::DBusProxyFlags::DO_NOT_LOAD_PROPERTIES, None,
        "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.portal.Settings",
    );
    let Ok(portal) = portal.await else { return };
    let again = changed.clone();
    // The typed way asks for closures that can go to other threads.
    portal.connect_local("g-signal", false, move |values| {
        let news = values[3].get::<glib::Variant>().ok()?;
        if values[2].get() == Ok("SettingChanged") && news.child_value(0).str() == Some(WHAT.0) && news.child_value(1).str() == Some(WHAT.1) {
            theme::set_dark(is_dark(news.child_value(2)));
            again();
        }
        None
    });
    if let Ok(answer) = portal.call_future("Read", Some(&WHAT.to_variant()), gio::DBusCallFlags::NONE, 2000).await {
        theme::set_dark(is_dark(answer.child_value(0)));
        changed();
    }
    // It goes on listening as long as the app is open.
    std::mem::forget(portal);
}

fn main() -> glib::ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).map(|arg| arg.to_string_lossy().into_owned()).collect();
    if args.first().is_some_and(|first| first == "config") {
        return match settings::command(&args[1..], &state::file()) {
            Ok(said) => {
                println!("{said}");
                glib::ExitCode::SUCCESS
            }
            Err(wrong) => {
                eprintln!("folha: {wrong}");
                glib::ExitCode::FAILURE
            }
        };
    }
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
            // Before anything is saved: this is someone's first time.
            let first = !state::file().exists();
            app.show_home();
            if first {
                app.show_welcome();
            }
        }
    });
    gtk_app.connect_open(move |gtk_app, files, _| {
        if let Some(path) = files.first().and_then(|file| file.path()) {
            let (app, fresh) = window(gtk_app);
            if fresh {
                app.refresh();
            }
            app.read(&path);
        }
    });
    gtk_app.run()
}

#[test]
fn follows_omarchy_color_edits_across_theme_switches() {
    use std::{fs, os::unix::fs::symlink};

    let current = glib::mkdtemp(std::env::temp_dir().join("folha-XXXXXX")).unwrap();
    let (folder, next) = (current.join("theme"), current.join("next-theme"));
    let (first, second, link) = (current.join("first"), current.join("second"), current.join("link"));
    let colors = folder.join("colors.toml");
    fs::create_dir(&folder).unwrap();
    fs::write(&colors, "background = '#112233'").unwrap();
    glib::MainContext::new().block_on(async {
        let heard = Rc::new(Cell::new(false));
        let signal = heard.clone();
        let _watch = watch_omarchy(gio::File::for_path(&colors), Rc::new(move || signal.set(true))).unwrap();
        let check = || async {
            for _ in 0..100 {
                glib::timeout_future(Duration::from_millis(10)).await;
                if heard.replace(false) {
                    return;
                }
            }
            panic!("missed a change to the theme");
        };
        let settle = || async {
            let mut quiet = 0;
            while quiet < 25 {
                glib::timeout_future(Duration::from_millis(10)).await;
                quiet = if heard.replace(false) { 0 } else { quiet + 1 };
            }
        };
        fs::write(&colors, "background = '#334455'").unwrap();
        check().await;
        settle().await;
        fs::create_dir(&next).unwrap();
        fs::write(next.join("colors.toml"), "background = '#556677'").unwrap();
        fs::remove_dir_all(&folder).unwrap();
        fs::rename(&next, &folder).unwrap();
        check().await;
        settle().await;
        fs::write(&colors, "background = '#778899'").unwrap();
        check().await;
        settle().await;
        // Replace a symlink without deleting it first, like `ln -nsf`.
        for (target, value) in [(&first, "#8899aa"), (&second, "#99aabb")] {
            fs::create_dir(target).unwrap();
            fs::write(target.join("colors.toml"), format!("background = '{value}'")).unwrap();
        }
        fs::remove_dir_all(&folder).unwrap();
        symlink(&first, &folder).unwrap();
        check().await;
        settle().await;
        symlink(&second, &link).unwrap();
        fs::rename(&link, &folder).unwrap();
        check().await;
        settle().await;
        fs::write(&colors, "background = '#aabbcc'").unwrap();
        check().await;
    });
    fs::remove_dir_all(current).unwrap();
}
