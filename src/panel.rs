use std::{cell::{Cell, RefCell}, rc::Rc};

use gtk4::{self as gtk, gdk, glib, prelude::*};

use crate::{poster::plural, lang::{follow, tr}, pen::Canvas};

pub fn label(text: &str, class: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .css_classes([class])
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build()
}

/// Asks the window to act as if a key was pressed, or an option chosen: see `App::press`.
pub fn press(widget: &impl IsA<gtk::Widget>, names: &[&str]) {
    let (widget, names) = (widget.clone().upcast::<gtk::Widget>(), names.iter().map(|name| name.to_variant()).collect::<Vec<_>>());
    // After the click is over: the answer may rewrite the very label that was clicked.
    glib::idle_add_local_once(move || {
        for name in names {
            _ = widget.activate_action("win.press", Some(&name));
        }
    });
}

/// Makes the links of a label work as keys.
pub fn clickable(label: &gtk::Label) {
    // They have keys, so Tab doesn't need to stop at them.
    label.set_can_focus(false);
    label.connect_activate_link(|label, name| {
        press(label, &[name]);
        glib::Propagation::Stop
    });
}

/// A line for `hint`, whose keys can also be clicked. It wraps, so that all of them are always in sight.
pub fn foot(class: &str) -> gtk::Label {
    let foot = label("", class);
    foot.set_ellipsize(gtk::pango::EllipsizeMode::None);
    foot.set_wrap(true);
    clickable(&foot);
    // CSS would underline every link of the line, and not only the one under the mouse.
    let motion = gtk::EventControllerMotion::new();
    motion.connect_motion(|motion, x, y| {
        let Some(foot) = motion.widget().and_downcast::<gtk::Label>() else { return };
        let (from_x, from_y) = foot.layout_offsets();
        let scale = f64::from(gtk::pango::SCALE);
        let (inside, at, _) = foot.layout().xy_to_index(((x - f64::from(from_x)) * scale) as i32, ((y - f64::from(from_y)) * scale) as i32);
        underline(&foot, (inside && foot.current_uri().is_some()).then_some(at as usize));
    });
    motion.connect_leave(|motion| {
        motion.widget().and_downcast::<gtk::Label>().inspect(|foot| underline(foot, None));
    });
    foot.add_controller(motion);
    foot
}

/// Underlines the part of a hint around a byte of its text.
fn underline(foot: &gtk::Label, at: Option<usize>) {
    let text = foot.text();
    let part = at.filter(|at| text.is_char_boundary(*at)).map(|at| {
        let from = text[..at].rfind(" · ").map_or(0, |i| i + " · ".len());
        (from as u32, text[at..].find(" · ").map_or(text.len(), |i| at + i) as u32)
    });
    let now = foot.attributes().and_then(|attributes| attributes.attributes().first().map(|line| (line.start_index(), line.end_index())));
    if part == now {
        return;
    }
    let attributes = part.map(|(from, to)| {
        let mut line = gtk::pango::AttrInt::new_underline(gtk::pango::Underline::Single);
        line.set_start_index(from);
        line.set_end_index(to);
        let attributes = gtk::pango::AttrList::new();
        attributes.insert(line);
        attributes
    });
    foot.set_attributes(attributes.as_ref());
}

thread_local! {
    /// Whether h, j, k and l work as arrows too, and the hints show them.
    static VIM: Cell<bool> = const { Cell::new(false) };
}

pub fn use_vim(on: bool) {
    VIM.set(on);
}

const VIM_KEYS: [(&str, &str); 4] = [("←", "h"), ("↓", "j"), ("↑", "k"), ("→", "l")];

/// The arrow a vim key stands for, and whether it is with shift.
pub fn arrow(key: gdk::Key) -> Option<(gdk::Key, bool)> {
    let letter = key.to_lower().name().filter(|_| VIM.get())?;
    let (arrow, _) = VIM_KEYS.iter().find(|(_, vim)| *vim == letter)?;
    Some((key_named(arrow)?, key.is_upper() && !key.is_lower()))
}

/// The arrows of a hint as the letters that stand for them, if the reader wants those.
pub fn in_vim(text: &str) -> String {
    if !VIM.get() {
        return text.into();
    }
    let text = text.replace("↑ ↓", "↓ ↑");
    let letter = |word: &str| VIM_KEYS.iter().find(|(arrow, _)| *arrow == word).map(|(_, letter)| *letter);
    let (mut words, mut held) = (vec![], false);
    let mut all = text.split(' ').peekable();
    while let Some(word) = all.next() {
        match letter(word) {
            _ if word == "shift" && all.peek().is_some_and(|next| letter(next).is_some()) => held = true,
            Some(letter) => words.push(if held { letter.to_uppercase() } else { letter.into() }),
            None => {
                held = false;
                words.push(word.into());
            }
        }
    }
    words.join(" ")
}

/// The key with this name in a hint or in the list of keys, with or without shift.
pub fn key_named(name: &str) -> Option<gdk::Key> {
    let name = match name.strip_prefix("shift ").unwrap_or(name) {
        "enter" => "Return",
        "esc" => "Escape",
        "backspace" => "BackSpace",
        "tab" => "Tab",
        "space" | "espaço" | "espacio" => "space",
        "←" => "Left",
        "→" => "Right",
        "↑" => "Up",
        "↓" => "Down",
        "/" => "slash",
        "?" => "question",
        "+" => "plus",
        "−" => "minus",
        _ if name.len() == 1 && name.chars().all(|c| c.is_ascii_alphabetic()) => name,
        _ => return None,
    };
    gdk::Key::from_name(name)
}

/// A line of keys at the foot of a screen, in the chosen language.
pub fn named_hint(text: &'static str) -> gtk::Label {
    let label = foot("status");
    follow(&label, move |label| label.set_markup(&hint(tr(text))));
    label
}

/// Marks the keys in a hint like "enter opens · j k choose", and leaves the words quieter. Each key is a link for `foot`.
pub fn hint(text: &str) -> String {
    const NAMES: [&str; 11] = ["enter", "shift", "esc", "tab", "backspace", "/", "←", "→", "↑", "↓", "?"];
    let text = in_vim(text);
    let is_key = |word: &str| NAMES.contains(&word) || (word.len() == 1 && word.chars().all(|c| c.is_ascii_alphabetic()));
    let part = |part: &str| {
        let words: Vec<_> = part.split(' ').collect();
        let keys = words.iter().take_while(|word| is_key(word)).count();
        // In Portuguese and Spanish these are words too: "a nota mudou enquanto eu salvava".
        let sentence = keys == 1 && ["a", "e", "o", "y"].contains(&words[0]) && words.len() > 4;
        let keys = if sentence { 0 } else { keys };
        let (keys, words) = words.split_at(keys);
        // A key stays on the line of what it does.
        let said = glib::markup_escape_text(&words.join(if keys.is_empty() { " " } else { "\u{a0}" }));
        let said = if said.is_empty() { String::new() } else { format!("<span alpha='65%'>{said}</span>") };
        match keys {
            [] => said,
            [key] => format!("<a href='{key}'><b>{key}</b>{}{said}</a>", if said.is_empty() { "" } else { "\u{a0}" }),
            ["shift", arrows @ ..] if arrows.iter().all(|key| VIM_KEYS.iter().any(|(arrow, _)| arrow == key)) => {
                let arrows = arrows.iter().map(|key| format!("<a href='shift {key}'><b>{key}</b></a>")).collect::<Vec<_>>();
                format!("<b>shift</b>\u{a0}{}\u{a0}{said}", arrows.join("\u{a0}"))
            }
            // Two at once can't be clicked.
            ["shift", ..] => format!("<b>{}</b>\u{a0}{said}", keys.join("\u{a0}")),
            _ => format!("{}\u{a0}{said}", keys.iter().map(|key| format!("<a href='{key}'><b>{key}</b></a>")).collect::<Vec<_>>().join("\u{a0}")),
        }
    };
    text.split(" · ").map(part).collect::<Vec<_>>().join("<span alpha='40%'> · </span>")
}

/// Dots that lead the eye across, as in a printed table of contents.
pub fn leader() -> Canvas {
    let leader = Canvas::new(24, 12);
    leader.set_hexpand(true);
    leader.set_valign(gtk::Align::Center);
    leader.set_draw(|pen, width, _| pen.dotted(0.0, 9.0, width));
    leader
}

/// A key as it is on the keyboard. Two spaces separate keys that do the same, and one the keys of a sequence.
fn caps(keys: &str) -> gtk::Box {
    let caps = gtk::Box::builder().spacing(6).valign(gtk::Align::Start).build();
    for keys in in_vim(keys).split("  ") {
        let first = first_of(keys);
        for key in keys.split(' ') {
            let cap = label(key, "cap");
            press_on_click(&cap, first);
            caps.append(&cap);
        }
    }
    caps
}

/// What to press for the first of some keys. Shift goes with the one after it.
fn first_of(keys: &str) -> &str {
    let keys = keys.split("  ").next().unwrap_or(keys);
    if keys.starts_with("shift ") { keys } else { keys.split(' ').next().unwrap_or(keys) }
}

/// Leaves the list of keys and presses one of them.
fn press_on_click(widget: &impl IsA<gtk::Widget>, key: &str) {
    if key_named(key).is_none() {
        return;
    }
    let (click, key) = (gtk::GestureClick::new(), key.to_owned());
    click.connect_released(move |click, _, _, _| {
        click.widget().inspect(|widget| press(widget, &["esc", &key]));
    });
    widget.add_controller(click);
    widget.add_css_class("press");
    widget.set_cursor_from_name(Some("pointer"));
}

/// How much of a progress bar to fill. GTK draws an empty one several times thicker, and refuses more than 1.
pub fn filled(percent: f64) -> f64 {
    (percent / 100.0).clamp(0.001, 1.0)
}

/// A label of the app itself, in the chosen language.
pub fn named(text: &'static str, class: &str) -> gtk::Label {
    let label = label("", class);
    follow(&label, move |label| label.set_text(tr(text)));
    label
}

/// A screen's name, with room for a detail on the right.
pub fn header(name: &'static str) -> (gtk::Box, gtk::Label, gtk::Label) {
    let header = gtk::Box::builder().css_classes(["header"]).build();
    let name = if name.is_empty() { label("", "name") } else { named(name, "name") };
    name.set_hexpand(true);
    let detail = label("", "dim");
    header.append(&name);
    header.append(&detail);
    (header, name, detail)
}

/// A square for each page of a chapter, or for a few of them if it is very long.
#[derive(Clone, Default)]
pub struct Pages {
    pub count: usize,
    /// How many were read.
    pub read: usize,
    pub figures: Vec<usize>,
    pub highlights: Vec<usize>,
}

impl Pages {
    fn draw(self) -> Canvas {
        const SIDE: f32 = 10.0;
        const STEP: f32 = 13.0;
        let canvas = Canvas::new((self.count as f32 * STEP) as i32, SIDE as i32);
        canvas.set_valign(gtk::Align::Center);
        canvas.set_draw(move |pen, _, _| {
            for page in 0..self.count {
                let x = page as f32 * STEP;
                let read = page < self.read;
                if read {
                    pen.fill(x, 0.0, SIDE, SIDE, &pen.accent);
                } else {
                    pen.frame_in(x, 0.0, SIDE, SIDE, 1.0, if pen.rich { &pen.muted } else { &pen.ink });
                }
                if self.highlights.contains(&page) {
                    let ink = if read { &pen.on_accent } else { &pen.highlight };
                    pen.fill(x + 3.0, 3.0, SIDE - 6.0, SIDE - 6.0, ink);
                } else if self.figures.contains(&page) {
                    let ink = if read { &pen.on_accent } else { &pen.link };
                    pen.shape(&[(x + 2.0, SIDE - 2.0), (x + SIDE - 2.0, SIDE - 2.0), (x + SIDE - 2.0, 2.0)], ink);
                }
            }
        });
        canvas
    }
}

#[derive(Default)]
pub struct Row {
    /// Pango markup.
    pub text: String,
    pub detail: String,
    pub depth: usize,
    /// Rows in a sequence with the same section share one heading.
    pub section: String,
    /// Drawn elsewhere, in place of all the rest.
    pub body: Option<gtk::Widget>,
    /// Something drawn right after the text.
    pub art: Option<gtk::Widget>,
    /// A chapter's pages, drawn before its name.
    pub pages: Option<Pages>,
    /// The chapter this row belongs to. The ones after its first show only when it is unfolded.
    pub group: Option<usize>,
    /// Fills a bar next to the detail, in percent.
    pub bar: Option<f64>,
}

/// A list over the page: contents, bookmarks, search, highlights, settings or keys.
pub struct Panel {
    pub widget: gtk::Box,
    /// Whether it is a short one, with the page in sight.
    low: bool,
    name: gtk::Label,
    detail: gtk::Label,
    search: gtk::Entry,
    list: gtk::ListBox,
    rows: gtk::ScrolledWindow,
    nothing: gtk::Label,
    hint: gtk::Label,
    sections: Rc<RefCell<Vec<String>>>,
    groups: Rc<RefCell<Vec<Option<usize>>>>,
    unfolded: Rc<Cell<Option<usize>>>,
    heads: Rc<RefCell<Option<Head>>>,
    focused: Rc<RefCell<Option<Focused>>>,
}

/// Draws what goes over a section, from its first row.
type Head = Box<dyn Fn(usize) -> Option<gtk::Widget>>;
type Focused = Box<dyn Fn(usize)>;

impl Panel {
    pub fn new() -> Self {
        let widget = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .css_classes(["screen", "panel"])
            .visible(false)
            .build();
        let (header, name, detail) = header("");
        let search = gtk::Entry::builder().visible(false).build();
        follow(&search, |search| search.set_placeholder_text(Some(tr("search the book"))));
        let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::None).build();
        let nothing = label("", "empty");
        nothing.set_valign(gtk::Align::Start);
        nothing.set_ellipsize(gtk::pango::EllipsizeMode::None);
        nothing.set_wrap(true);
        let rows = gtk::ScrolledWindow::builder().child(&list).hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).build();
        let hint = foot("status");
        widget.append(&header);
        widget.append(&search);
        widget.append(&rows);
        widget.append(&hint);

        let sections: Rc<RefCell<Vec<String>>> = Rc::default();
        let names = sections.clone();
        let heads: Rc<RefCell<Option<Head>>> = Rc::default();
        let drawn = heads.clone();
        list.set_header_func(move |row, before| {
            let names = names.borrow();
            let section = |row: &gtk::ListBoxRow| names.get(row.index() as usize).filter(|name| !name.is_empty());
            let name = section(row).filter(|name| before.and_then(section) != Some(name));
            let head = name.map(|name| {
                let drawn = drawn.borrow().as_ref().and_then(|head| head(row.index() as usize));
                drawn.unwrap_or_else(|| label(name, "section").upcast())
            });
            row.set_header(head.as_ref());
        });
        let groups: Rc<RefCell<Vec<Option<usize>>>> = Rc::default();
        let unfolded: Rc<Cell<Option<usize>>> = Rc::default();
        let (of, open) = (groups.clone(), unfolded.clone());
        list.set_filter_func(move |row| {
            let (groups, i) = (of.borrow(), row.index() as usize);
            let group = groups.get(i).copied().flatten();
            group.is_none() || group == open.get() || i == 0 || groups[i - 1] != group
        });
        Panel { widget, low: false, name, detail, search, list, rows, nothing, hint, sections, groups, unfolded, heads, focused: Rc::default() }
    }

    /// A short one at the bottom, that leaves the page in sight.
    pub fn sheet() -> Self {
        let panel = Panel { low: true, ..Self::new() };
        panel.widget.set_css_classes(&["sheet"]);
        panel.widget.set_valign(gtk::Align::End);
        panel.rows.set_propagate_natural_height(true);
        // Answers are read, and long lines are hard to follow.
        panel.nothing.add_css_class("answer");
        panel.nothing.set_max_width_chars(90);
        panel.nothing.set_halign(gtk::Align::Start);
        panel
    }

    pub fn connect_chosen(&self, chosen: impl Fn(usize) + 'static) {
        self.list.connect_row_activated(move |_, row| chosen(row.index() as usize));
    }

    pub fn set_heads(&self, head: impl Fn(usize) -> Option<gtk::Widget> + 'static) {
        self.heads.replace(Some(Box::new(head)));
    }

    /// One click only takes the row, and two open it.
    pub fn open_on_double_click(&self) {
        self.list.set_activate_on_single_click(false);
    }

    /// Hears of the rows with a body of their own that get the focus.
    pub fn connect_focused(&self, focused: impl Fn(usize) + 'static) {
        self.focused.replace(Some(Box::new(focused)));
    }

    pub fn connect_search(&self, search: impl Fn(&str) + 'static) {
        self.search.connect_activate(move |entry| search(&entry.text()));
    }

    pub fn connect_typed(&self, typed: impl Fn(&str) + 'static) {
        self.search.connect_changed(move |entry| typed(&entry.text()));
    }

    pub fn is_open(&self) -> bool {
        self.widget.is_visible()
    }

    fn fill(&self, nothing: &str, rows: Vec<Row>) {
        self.nothing.set_text(nothing);
        self.list.remove_all();
        // GTK removes the placeholder along with the rows.
        self.list.set_placeholder(Some(&self.nothing));
        self.sections.replace(rows.iter().map(|row| row.section.clone()).collect());
        self.groups.replace(rows.iter().map(|row| row.group).collect());
        self.unfolded.set(None);
        // Every chapter's squares start at the same place.
        let squares = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
        for (i, row) in rows.into_iter().enumerate() {
            if let Some(body) = row.body {
                self.list.append(&body);
                if let Some(row) = body.parent() {
                    row.add_css_class("passage");
                    let focused = self.focused.clone();
                    row.connect_has_focus_notify(move |row| {
                        focused.borrow().iter().filter(|_| row.has_focus()).for_each(|focused| focused(i));
                    });
                }
                continue;
            }
            let led = row.pages.is_some();
            let line = gtk::Box::builder().spacing(24).margin_start(24 * row.depth.min(8) as i32).build();
            let text = label("", "text");
            text.set_markup(&row.text);
            clickable(&text);
            text.set_hexpand(row.pages.is_none() && row.art.is_none());
            line.append(&text);
            row.art.iter().for_each(|art| line.append(art));
            if let Some(pages) = row.pages {
                let pages = pages.draw();
                squares.add_widget(&pages);
                line.append(&leader());
                line.append(&pages);
            }
            let detail = label(&row.detail, "dim");
            if let Some(percent) = row.bar {
                let bar = gtk::ProgressBar::builder().fraction(filled(percent)).valign(gtk::Align::Center).width_request(260).build();
                line.append(&bar);
                detail.set_width_chars(8);
                detail.set_xalign(1.0);
            }
            line.append(&detail);
            self.list.append(&line);
            if led {
                line.parent().inspect(|row| row.add_css_class("led"));
            }
        }
    }

    pub fn show(&self, name: &str, nothing: &str, hint: &str, rows: Vec<Row>, selected: usize) {
        self.name.set_text(name);
        self.detail.set_text("");
        self.set_hint(hint);
        self.search.set_visible(false);
        if let Some(root) = self.widget.root().filter(|_| self.low) {
            self.rows.set_max_content_height((root.height() * 2 / 5).clamp(120, 420));
        }
        self.fill(nothing, rows);
        self.widget.set_visible(true);
        self.select(selected);
    }

    /// Markup to read, instead of rows.
    pub fn show_text(&self, name: &str, text: &str, hint: &str) {
        self.show(name, "", hint, vec![], 0);
        self.write(text);
    }

    pub fn write(&self, text: &str) {
        self.nothing.set_markup(text);
        self.rows.vadjustment().set_value(0.0);
    }

    /// An entry that shows something as it is typed in.
    pub fn show_entry(&self, name: &str, what: &str, typed: &str, hint: &str) {
        self.show(name, "", hint, vec![], 0);
        self.search.set_placeholder_text(Some(what));
        self.search.set_visible(true);
        self.search.set_text("");
        self.search.set_text(typed);
        self.search.grab_focus();
        self.search.set_position(-1);
    }

    /// Brings the last search back, to go through its results one by one.
    pub fn show_search(&self) {
        let again = self.name.text() == tr("Search") && !self.sections.borrow().is_empty();
        self.name.set_text(tr("Search"));
        self.detail.set_text("");
        self.set_hint(tr("enter searches and opens · / changes the search · esc back"));
        self.search.set_visible(true);
        if !again {
            self.search.set_text("");
            self.fill(tr("Type and press enter."), vec![]);
        }
        self.widget.set_visible(true);
        self.search.grab_focus();
    }

    pub fn show_results(&self, rows: Vec<Row>, limit: usize) {
        let count = rows.len();
        self.fill(tr("Nothing found."), rows);
        self.set_hint(&match count {
            0 => tr("enter searches · esc back").into(),
            count if count == limit => t!("only the first {} passages · enter opens · / changes the search · esc back", limit),
            count => t!("{} · enter opens · / changes the search · esc back", plural(count, tr("passage"), tr("passages")).unwrap_or_default()),
        });
        self.select(0);
    }

    pub fn set_detail(&self, detail: &str) {
        self.detail.set_text(detail);
    }

    pub fn set_hint(&self, text: &str) {
        self.hint.set_markup(&hint(text));
    }

    /// What there is to say of a finished book.
    pub fn show_end(&self, title: &str, author: &str, done: &str, hint: &str) {
        self.show("", "", hint, vec![], 0);
        let page = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical).halign(gtk::Align::Center).valign(gtk::Align::Center).css_classes(["finished"]).build();
        // The ornament that closes a book.
        let mark = Canvas::new(120, 28);
        mark.set_halign(gtk::Align::Center);
        mark.set_draw(|pen, width, height| {
            let (x, y) = (width / 2.0, height / 2.0);
            pen.shape(&[(x - 8.0, y), (x, y - 8.0), (x + 8.0, y), (x, y + 8.0)], &pen.accent);
            let line = if pen.rich { pen.muted } else { pen.ink };
            pen.fill(0.0, y - 1.0, x - 18.0, 2.0, &line);
            pen.fill(x + 18.0, y - 1.0, x - 18.0, 2.0, &line);
        });
        page.append(&mark);
        for (text, class) in [(title, "big"), (author, "dim"), (done, "done")] {
            let line = gtk::Label::builder()
                .label(text).wrap(true).justify(gtk::Justification::Center).max_width_chars(40).css_classes([class]).build();
            line.set_visible(!text.is_empty());
            page.append(&line);
        }
        // `fill` puts the usual text back in its place.
        self.list.set_placeholder(Some(&page));
        // The keys come here, and not to the page underneath.
        self.list.grab_focus();
    }

    /// Every key at once: name of each section, and its keys and what they do.
    pub fn show_keys(&self, name: &str, hint: &str, sections: &[(&'static str, &[(&'static str, &'static str)])]) {
        self.show(name, "", hint, vec![], 0);
        let page = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None).homogeneous(true).can_focus(false)
            .max_children_per_line(3).column_spacing(48).row_spacing(12).valign(gtk::Align::Start).build();
        for (section, keys) in sections {
            let grid = gtk::Grid::builder().row_spacing(9).column_spacing(18).build();
            grid.attach(&label(tr(section), "section"), 0, 0, 2, 1);
            for (i, (keys, action)) in keys.iter().enumerate() {
                let action = label(tr(action), "text");
                action.set_ellipsize(gtk::pango::EllipsizeMode::None);
                action.set_wrap(true);
                action.set_max_width_chars(34);
                press_on_click(&action, first_of(tr(keys)));
                grid.attach(&caps(tr(keys)), 0, i as i32 + 1, 1, 1);
                grid.attach(&action, 1, i as i32 + 1, 1, 1);
            }
            page.insert(&grid, -1);
        }
        // `fill` puts the usual text back in its place.
        self.list.set_placeholder(Some(&page));
    }

    pub fn selected(&self) -> Option<usize> {
        self.list.focus_child()?.downcast::<gtk::ListBoxRow>().ok().map(|row| row.index() as usize)
    }

    /// Focuses a row and scrolls to it. An empty list leaves the focus on the search.
    pub fn select(&self, index: usize) {
        let last = self.sections.borrow().len().saturating_sub(1);
        let Some(row) = self.list.row_at_index(index.min(last) as i32) else {
            if self.search.get_visible() {
                self.search.grab_focus();
            }
            return;
        };
        row.grab_focus();
        // New rows only have a place to scroll to after a frame.
        let (rows, frames) = (self.rows.clone(), Cell::new(0));
        row.add_tick_callback(move |row, _| {
            if frames.replace(frames.get() + 1) == 0 {
                return glib::ControlFlow::Continue;
            }
            if let Some(place) = row.compute_bounds(&rows).filter(|_| row.has_focus()) {
                let scroll = rows.vadjustment();
                scroll.set_value(scroll.value() + f64::from(place.y()) - scroll.page_size() / 3.0);
            }
            glib::ControlFlow::Break
        });
    }

    /// Like `Reader::key`.
    pub fn key(&self, key: gdk::Key) -> Option<bool> {
        use gdk::Key;
        if self.search.get_visible() && self.search.focus_child().is_some() {
            if key == Key::Down {
                self.select(0);
                return Some(true);
            }
            return Some(false);
        }
        let direction = match key {
            Key::Down => gtk::DirectionType::Down,
            Key::Up => gtk::DirectionType::Up,
            Key::slash if self.search.get_visible() => return Some(self.search.grab_focus()),
            Key::q => return None,
            Key::Right | Key::Left => {
                let row = self.selected();
                let Some((row, group)) = row.and_then(|row| Some((row, self.groups.borrow().get(row).copied().flatten()?))) else {
                    return Some(false);
                };
                let open = key == Key::Right;
                self.unfolded.set(open.then_some(group));
                let head = self.groups.borrow().iter().position(|g| *g == Some(group)).unwrap_or(row);
                self.list.invalidate_filter();
                self.select(if open { row } else { head });
                return Some(true);
            }
            _ => return Some(false),
        };
        if self.sections.borrow().is_empty() {
            let scroll = self.rows.vadjustment();
            scroll.set_value(scroll.value() + if key == Key::Down { 80.0 } else { -80.0 });
        } else {
            self.widget.child_focus(direction);
            if self.selected() == Some(0) {
                // What is over the first row comes along.
                self.rows.vadjustment().set_value(0.0);
            }
        }
        Some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_the_keys_of_a_hint_from_its_words() {
        assert_eq!(hint("esc back"), "<a href='esc'><b>esc</b>\u{a0}<span alpha='65%'>back</span></a>");
        assert_eq!(hint("← → books").matches("<a href=").count(), 2);
        assert!(!hint("shift enter new line").contains("<a "));
        assert_eq!(hint("square = page · esc back").matches("<b>").count(), 1);
        for part in ["enter", "esc", "tab", "backspace", "/", "?", "←", "→", "↑", "↓", "J", "espaço", "+", "−"] {
            assert!(key_named(part).is_some(), "{part}");
        }
        assert_eq!(["→  space", "v e", "shift →  shift ←"].map(first_of), ["→", "v", "shift →"]);
        assert_eq!(hint("shift ↑ ↓ extend").matches("<a href='shift ").count(), 2);
        assert!(!hint("a página não abriu porque o site respondeu com <erro>").contains("<b>"));
    }

    #[test]
    fn vim_letters_stand_for_the_arrows() {
        assert_eq!(arrow(gdk::Key::j), None);
        assert_eq!(in_vim("↑ ↓ choose"), "↑ ↓ choose");
        use_vim(true);
        assert_eq!(arrow(gdk::Key::j), Some((gdk::Key::Down, false)));
        assert_eq!(arrow(gdk::Key::H), Some((gdk::Key::Left, true)));
        assert_eq!(arrow(gdk::Key::n), None);
        assert_eq!(in_vim("↑ ↓ choose · shift ↑ ↓ extend · ← → change"), "j k choose · J K extend · h l change");
        assert_eq!(in_vim("shift →  shift ←"), "L  H");
        assert_eq!(in_vim("shift enter new line"), "shift enter new line");
        use_vim(false);
    }
}
