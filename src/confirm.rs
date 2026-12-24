//! Asks before something that can't be undone, showing what would be lost.

use std::{cell::RefCell, rc::Rc};

use gtk4::{self as gtk, gdk, glib, prelude::*};

use crate::{lang::tr, panel::{label, named_hint}};

pub struct Confirm {
    /// Covers the window, so that nothing underneath can be clicked.
    pub widget: gtk::Box,
    title: gtk::Label,
    lost: gtk::Label,
    detail: gtk::Label,
    keep: gtk::Button,
    go: gtk::Button,
    act: RefCell<Option<Box<dyn FnOnce()>>>,
    /// Where the focus was.
    before: RefCell<Option<gtk::Widget>>,
}

impl Confirm {
    pub fn new() -> Rc<Self> {
        let widget = gtk::Box::builder().css_classes(["veil"]).visible(false).build();
        let page = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .halign(gtk::Align::Center).valign(gtk::Align::Center).hexpand(true)
            .css_classes(["confirm"])
            .accessible_role(gtk::AccessibleRole::AlertDialog)
            .build();
        let title = label("", "title");
        let text = |class: &str| {
            let text = gtk::Label::builder()
                .xalign(0.0).wrap(true).wrap_mode(gtk::pango::WrapMode::WordChar).width_chars(44).max_width_chars(44).css_classes([class]).build();
            page.append(&text);
            text
        };
        page.append(&title);
        let lost = text("lost");
        lost.set_lines(4);
        lost.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let detail = text("dim");
        let buttons = gtk::Box::builder().spacing(12).halign(gtk::Align::End).css_classes(["choices"]).build();
        let [keep, go] = [(); 2].map(|()| {
            let button = gtk::Button::builder().css_classes(["choice"]).build();
            buttons.append(&button);
            button
        });
        page.append(&buttons);
        page.append(&named_hint("← → choose · enter confirms · esc cancels"));
        widget.append(&page);
        page.update_relation(&[
            gtk::accessible::Relation::LabelledBy(&[title.upcast_ref()]),
            gtk::accessible::Relation::DescribedBy(&[lost.upcast_ref(), detail.upcast_ref()]),
        ]);

        let this = Rc::new(Confirm { widget, title, lost, detail, keep, go, act: RefCell::default(), before: RefCell::default() });
        for (button, sure) in [(&this.keep, false), (&this.go, true)] {
            let weak = Rc::downgrade(&this);
            button.connect_clicked(move |_| {
                weak.upgrade().inspect(|confirm| confirm.close(sure));
            });
        }
        this
    }

    pub fn is_open(&self) -> bool {
        self.widget.is_visible()
    }

    /// `lost` is what would go away, and `choices` the safe one and the one that runs `act`.
    pub fn ask(&self, title: &str, lost: &str, detail: &str, choices: [&str; 2], act: impl FnOnce() + 'static) {
        self.title.set_text(title);
        self.lost.set_text(&lost.split_whitespace().collect::<Vec<_>>().join(" "));
        self.lost.set_visible(!lost.is_empty());
        self.detail.set_text(detail);
        self.detail.set_visible(!detail.is_empty());
        self.keep.set_label(choices[0]);
        self.go.set_label(choices[1]);
        self.act.replace(Some(Box::new(act)));
        self.before.replace(self.widget.root().and_then(|root| root.focus()));
        self.widget.set_visible(true);
        // A key pressed out of habit must not lose anything.
        self.keep.grab_focus();
    }

    /// Every key is for the question while it is open.
    pub fn key(&self, key: gdk::Key) {
        use gdk::Key;
        match key {
            Key::Escape => self.close(false),
            Key::Return | Key::KP_Enter | Key::space => self.close(self.go.is_focus()),
            Key::h | Key::Left => _ = self.keep.grab_focus(),
            Key::l | Key::Right => _ = self.go.grab_focus(),
            Key::Tab | Key::ISO_Left_Tab => _ = if self.go.is_focus() { self.keep.grab_focus() } else { self.go.grab_focus() },
            _ => {}
        }
    }

    fn close(&self, sure: bool) {
        let act = self.act.take();
        self.widget.set_visible(false);
        if let Some(before) = self.before.take() {
            // The usual way would select the text, and the next letter would replace it.
            match before.downcast_ref::<gtk::Text>() {
                Some(text) => _ = text.grab_focus_without_selecting(),
                None => _ = before.grab_focus(),
            }
        }
        if let Some(act) = act.filter(|_| sure) {
            // After the click or the key that chose it is over.
            glib::idle_add_local_once(act);
        }
    }
}

/// The question about a text that was written and not saved.
pub fn discard(confirm: &Confirm, text: &str, act: impl FnOnce() + 'static) {
    confirm.ask(tr("Discard what you wrote?"), text, "", [tr("keep writing"), tr("discard")], act);
}
