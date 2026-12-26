//! The home: the shelf, what is known about the thing in hand, and the drawers.

use std::{cell::{Cell, RefCell}, collections::{HashMap, HashSet}, hash::RandomState, path::{Path, PathBuf}, rc::Rc};

use gtk4::{self as gtk, gdk, glib, prelude::*};

use crate::{
    lang::{self, tr},
    app::shelf_name,
    epub::{self, Epub},
    library::{self, Entry, Order},
    panel::{self, label, named},
    pen::{Canvas, Pen},
    poster::plural,
    report,
    ruler::{self, Block},
    shelf::{Item, Shelf},
    state::State,
    stats::{self, Period, Reading},
    theme::Theme,
};

/// Below this the drawers show only their names.
const SHORT: i32 = 720;
const NARROW: i32 = 1250;

pub enum Act {
    Read(PathBuf),
    Library,
    Highlights,
    Time,
    Article,
    Settings,
}

/// Something highlighted or written a while ago.
#[derive(Clone, PartialEq)]
pub struct Quote {
    pub text: String,
    pub title: String,
}

/// Everything the home shows.
#[derive(Default)]
pub struct Facts {
    pub entries: Vec<Entry>,
    pub quote: Option<Quote>,
    pub state: State,
    pub readings: Vec<Reading>,
    pub settings: String,
    pub is_article: Vec<bool>,
}

/// What the themes are shown with: the reader's own shelf and the book in hand.
pub struct Sample {
    pub path: Option<PathBuf>,
    pub title: String,
    pub percent: f64,
    pub blocks: Rc<Vec<Block>>,
    pub shelf: Box<Shown>,
}

type Shown = dyn Fn(&Pen, Option<(&gdk::Texture, &Theme)>, f32, f32);

impl Default for Sample {
    fn default() -> Self {
        Sample { path: None, title: String::new(), percent: 0.0, blocks: Rc::default(), shelf: Box::new(|_, _, _, _| ()) }
    }
}

struct Drawer {
    button: gtk::Button,
    detail: gtk::Label,
    knob: gtk::Box,
}

pub struct Home {
    pub widget: gtk::Box,
    date: gtk::Label,
    /// Name of the shelf's order.
    order_name: gtk::Label,
    shelf: Rc<Shelf>,
    empty: gtk::Label,
    title: gtk::Label,
    right: gtk::Label,
    under: gtk::Label,
    under_right: gtk::Label,
    more: gtk::Stack,
    ruler: Canvas,
    text: gtk::Label,
    hint: gtk::Label,
    drawers: Vec<Drawer>,
    /// Name of the drawer that keeps articles.
    article: gtk::Label,
    drawer: Cell<usize>,
    in_drawers: Cell<bool>,
    facts: RefCell<Facts>,
    /// Chapters of the books already looked at.
    chapters: RefCell<HashMap<PathBuf, Rc<Vec<Block>>>>,
    items: RefCell<Vec<Item>>,
    order: Cell<Order>,
    /// Shuffles the shelf in one way until folha closes.
    chance: RandomState,
    /// The book in hand in each order.
    held: RefCell<[Option<PathBuf>; 3]>,
    act: Box<dyn Fn(Act)>,
}

const NAMES: [(&str, &str); 5] = [("Library", "/"), ("Highlights", "d"), ("Time", "s"), ("Save article", "n"), ("Settings", "a")];

fn today() -> String {
    glib::DateTime::now_local().map_or(String::new(), |now| {
        let (weekday, day, month) = (report::weekday(now.day_of_week() as usize - 1), now.day_of_month(), report::month(now.month()));
        lang::pick([format!("{weekday}, {month} {day}"), format!("{weekday}, {day} de {month}"), format!("{weekday}, {day} de {month}")])
    })
}

impl Home {
    pub fn new(act: impl Fn(Act) + 'static) -> Rc<Self> {
        let vertical = |class: &str| gtk::Box::builder().orientation(gtk::Orientation::Vertical).css_classes([class]).build();
        let widget = vertical("home");
        let line = |class: &str, left: &gtk::Label, right: &gtk::Label| {
            let line = gtk::Box::builder().spacing(24).css_classes([class]).build();
            left.set_hexpand(true);
            line.append(left);
            line.append(right);
            line
        };
        let date = label("", "dim");
        let (name, order_name) = (label("folha", "name"), label("", "dim"));
        let top = line("top", &order_name, &date);
        top.prepend(&name);
        widget.append(&top);
        let shelf = Shelf::new();
        widget.append(&shelf.widget);
        let empty = gtk::Label::builder()
            .css_classes(["title"]).wrap(true).justify(gtk::Justification::Center)
            .halign(gtk::Align::Center).valign(gtk::Align::Center).build();
        shelf.widget.add_overlay(&empty);

        let about = vertical("about");
        let (title, right, under, under_right) = (label("", "big"), label("", "side"), label("", "dim"), label("", "dim"));
        about.append(&line("first", &title, &right));
        about.append(&line("second", &under, &under_right));
        let more = gtk::Stack::new();
        let ruler = Canvas::new(-1, 64);
        let text = gtk::Label::builder()
            .xalign(0.0).yalign(0.0).wrap(true).lines(2).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["quote"]).build();
        more.add_named(&ruler, Some("ruler"));
        more.add_named(&text, Some("text"));
        about.append(&more);
        widget.append(&about);

        let cabinet = gtk::Box::builder().homogeneous(true).spacing(10).css_classes(["drawers"]).build();
        let drawers: Vec<_> = NAMES
            .iter()
            .map(|(name, key)| {
                let tag = vertical("tag");
                let name = named(name, "title");
                let head = line("", &name, &label(key, "title"));
                head.set_spacing(5);
                tag.append(&head);
                let detail = label("", "dim");
                tag.append(&detail);
                let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
                body.append(&tag);
                let knob = gtk::Box::builder().css_classes(["knob"]).halign(gtk::Align::Center).build();
                body.append(&knob);
                let button = gtk::Button::builder().child(&body).css_classes(["drawer"]).build();
                cabinet.append(&button);
                (Drawer { button, detail, knob }, name)
            })
            .collect();
        let article = drawers[3].1.clone();
        let drawers = drawers.into_iter().map(|(drawer, _)| drawer).collect();
        widget.append(&cabinet);
        let hint = panel::foot("hint");
        hint.set_justify(gtk::Justification::Center);
        hint.set_xalign(0.5);
        widget.append(&hint);

        let home = Rc::new(Home {
            widget, date, order_name, shelf, empty, title, right, under, under_right, more, ruler, text, hint, drawers, article,
            drawer: Cell::new(0),
            in_drawers: Cell::new(false),
            facts: RefCell::default(),
            chapters: RefCell::default(),
            items: RefCell::default(),
            order: Cell::new(Order::Read),
            chance: RandomState::new(),
            held: RefCell::default(),
            act: Box::new(act),
        });
        let weak = Rc::downgrade(&home);
        home.shelf.connect_resized(move || {
            weak.upgrade().inspect(|home| home.fit(home.widget.width(), home.widget.height()));
        });
        for (i, drawer) in home.drawers.iter().enumerate() {
            let weak = Rc::downgrade(&home);
            drawer.button.connect_has_focus_notify(move |button| {
                if let Some(home) = weak.upgrade().filter(|_| button.has_focus()) {
                    home.drawer.set(i);
                    home.in_drawers.set(true);
                    home.about_drawer(i);
                }
            });
            let weak = Rc::downgrade(&home);
            drawer.button.connect_clicked(move |_| {
                let act = [Act::Library, Act::Highlights, Act::Time, Act::Article, Act::Settings].into_iter().nth(i);
                weak.upgrade().zip(act).inspect(|(home, _)| home.drawer.set(i)).into_iter().for_each(|(home, act)| (home.act)(act));
            });
        }
        home
    }

    /// Hides the details in a small window.
    fn fit(&self, width: i32, height: i32) {
        for drawer in &self.drawers {
            drawer.detail.set_visible(height >= SHORT && width >= NARROW);
            drawer.knob.set_visible(height >= SHORT);
        }
        if width < NARROW { self.widget.add_css_class("narrow") } else { self.widget.remove_css_class("narrow") }
        self.article.set_text(tr(if width >= NARROW { NAMES[3].0 } else { "Save" }));
        let low = height < SHORT - 120;
        self.hint.set_visible(!low);
        if low { self.widget.add_css_class("low") } else { self.widget.remove_css_class("low") }
    }

    /// Forgets the covers too, when `again`.
    pub fn fill(self: &Rc<Self>, facts: Facts, again: bool) {
        self.date.set_text(&today());
        let (books, articles) = (facts.entries.iter().zip(&facts.is_article)).fold((0, 0), |(books, articles), (_, article)| {
            if *article { (books, articles + 1) } else { (books + 1, articles) }
        });
        let count = [plural(books, tr("book"), tr("books")), plural(articles, tr("article"), tr("articles"))].into_iter().flatten().collect::<Vec<_>>();
        let highlights: usize = facts.entries.iter().map(|entry| facts.state.highlights(&entry.key).len()).sum();
        let month = Period::this_month().span();
        let time = stats::totals(facts.readings.iter().filter(|r| month.contains(&r.at))).seconds;
        let details = [
            if count.is_empty() { tr("no books yet").into() } else { count.join(", ") },
            if highlights > 0 { t!("{} saved", highlights) } else { tr("none yet").into() },
            if time > 0.0 { t!("{} this month", stats::duration(time)) } else { tr("nothing this month").into() },
            tr("paste a link").into(),
            tr("theme and type").into(),
        ];
        for (drawer, detail) in self.drawers.iter().zip(&details) {
            drawer.detail.set_text(detail);
        }
        self.empty.set_text(&t!("Drop .epub files here, or put them in {}.", library::tilde(&library::folder())));
        self.facts.replace(facts);
        let items = self.items_in(self.order.get());
        self.empty.set_visible(items.is_empty());
        self.order_name.set_text(if items.is_empty() { "" } else { self.order.get().name() });
        if again || *self.items.borrow() != items {
            self.items.replace(items.clone());
            self.chapters.take();
            let front = self.front();
            let (weak, other) = (Rc::downgrade(self), Rc::downgrade(self));
            self.shelf.fill(
                items,
                front,
                move |i| {
                    let Some(home) = weak.upgrade() else { return };
                    home.in_drawers.set(false);
                    home.about_volume(i);
                },
                move |i| {
                    other.upgrade().inspect(|home| home.open(i));
                },
            );
            // Without the focus, as in a window opened behind another, nobody would say what is in hand.
            if !self.in_drawers.get() {
                self.about_volume(front);
            }
        }
    }

    /// What goes on the shelf: the books in some order, and the articles in their box after them.
    fn items_in(&self, order: Order) -> Vec<Item> {
        let facts = self.facts.borrow();
        let articles: HashSet<_> = facts.entries.iter().zip(&facts.is_article).filter(|(_, article)| **article).map(|(entry, _)| &entry.path).collect();
        let item = |entry: Entry| Item {
            article: articles.contains(&entry.path),
            title: entry.title, author: entry.author, path: entry.path, key: entry.key,
            percent: entry.percent, size: entry.size,
        };
        let mut items: Vec<_> = library::ordered(&facts.entries, order, &self.chance).into_iter().map(item).collect();
        items.sort_by_key(|item| item.article);
        items
    }

    /// Where the book in hand is in this order, or the first one if it is gone.
    fn front(&self) -> usize {
        let held = &self.held.borrow()[self.order.get() as usize];
        self.items.borrow().iter().position(|item| Some(&item.path) == held.as_ref()).unwrap_or(0)
    }

    /// Puts the shelf in the order some steps away; false if there is nothing on it.
    fn change_order(&self, step: isize) -> bool {
        let order = self.order.get().moved(step);
        let items = self.items_in(order);
        if items.is_empty() {
            return false;
        }
        self.order.set(order);
        self.order_name.set_text(order.name());
        let places: HashMap<_, _> = items.iter().enumerate().map(|(i, item)| (item.path.clone(), i)).collect();
        self.items.replace(items);
        let front = self.front();
        self.shelf.arrange(|item| places.get(&item.path).copied(), front);
        // From the drawers too: the eyes go to the books that moved.
        self.in_drawers.set(false);
        self.about_volume(front);
        self.shelf.focus(0);
        true
    }

    pub fn focus(&self) {
        if self.in_drawers.get() || !self.shelf.focus(0) {
            self.drawers[self.drawer.get()].button.grab_focus();
        }
        if self.in_drawers.get() { self.about_drawer(self.drawer.get()) }
    }

    /// Takes a book in hand.
    pub fn hold(&self, path: &Path) {
        let place = (0..).map_while(|i| self.shelf.item(i)).position(|item| item.path == path);
        if let Some(i) = place {
            self.in_drawers.set(false);
            self.shelf.take(i);
        }
    }

    pub fn arrive(&self) {
        self.shelf.arrive();
    }

    /// Back to the books, on the one just read. It is the first of the last read, wherever it was opened from.
    pub fn reset(&self, path: &Path) {
        self.in_drawers.set(false);
        let mut held = self.held.borrow_mut();
        held[Order::Read as usize] = None;
        held[self.order.get() as usize] = Some(path.to_owned());
    }

    /// The book's chapters, to draw it to scale.
    pub fn chapters(&self, path: &Path) -> Rc<Vec<Block>> {
        if let Some(blocks) = self.chapters.borrow().get(path) {
            return blocks.clone();
        }
        let blocks = Rc::new(Epub::open(path).map_or(vec![], |mut book| {
            let headings = book.contents();
            ruler::blocks(&book, &epub::parts(&book.title, &headings, book.spine.len()))
        }));
        self.chapters.borrow_mut().insert(path.to_owned(), blocks.clone());
        blocks
    }

    /// Chapters of a book and what was done with it: how much was read, in how long, and what was kept.
    pub fn about_book(&self, entry: &Entry) -> (Rc<Vec<Block>>, String) {
        let facts = self.facts.borrow();
        let seconds: f64 = facts.readings.iter().filter(|r| r.book == entry.key).map(|r| r.seconds).sum();
        let done = [
            Some(entry.percent.map_or_else(|| tr("new").into(), |percent| format!("{percent:.0}% {}", tr("read")))),
            (seconds >= 60.0).then(|| stats::duration(seconds)),
            plural(facts.state.highlights(&entry.key).len(), tr("highlight"), tr("highlights")),
        ];
        (self.chapters(&entry.path), done.into_iter().flatten().collect::<Vec<_>>().join(" · "))
    }

    pub fn sample(&self) -> Sample {
        // The last one read, whatever the shelf's order is.
        let Some(item) = self.items_in(Order::Read).into_iter().next().filter(|item| !item.article) else { return Sample::default() };
        let (shelf, path) = (self.shelf.clone(), item.path.clone());
        Sample {
            title: item.title, percent: item.percent.unwrap_or(0.0), blocks: self.chapters(&item.path), path: Some(item.path),
            shelf: Box::new(move |pen, cover, width, height| shelf.draw_in(pen, &path, cover, width, height)),
        }
    }

    fn open(&self, i: usize) {
        let Some(item) = self.shelf.item(i) else { return };
        (self.act)(Act::Read(item.path));
    }

    /// Moves between volumes and drawers, and changes the shelf's order; false if the key does something else.
    pub fn key(&self, key: gdk::Key) -> bool {
        use gdk::Key;
        let step = match key {
            Key::Left => -1,
            Key::Right => 1,
            Key::Down => {
                self.drawers[self.drawer.get()].button.grab_focus();
                return true;
            }
            Key::Up => {
                self.shelf.focus(0);
                return true;
            }
            Key::Tab => return self.change_order(1),
            Key::ISO_Left_Tab => return self.change_order(-1),
            _ => return false,
        };
        if self.shelf.has_focus() {
            self.shelf.focus(step);
        } else {
            let drawer = self.drawer.get().saturating_add_signed(step).min(self.drawers.len() - 1);
            self.drawers[drawer].button.grab_focus();
        }
        true
    }

    /// In the language just chosen.
    pub fn write_again(&self) {
        self.fit(self.widget.width(), self.widget.height());
        if self.in_drawers.get() {
            self.about_drawer(self.drawer.get());
        }
    }

    fn write(&self, title: &str, right: &str, under: &str, under_right: &str) {
        self.title.set_text(title);
        self.right.set_text(right);
        self.under.set_text(under);
        self.under_right.set_text(under_right);
    }

    fn set_hint(&self, hint: &str) {
        self.hint.set_markup(&panel::hint(hint));
    }

    fn write_text(&self, text: &str) {
        self.text.set_text(text);
        self.more.set_visible_child_name("text");
    }

    fn about_volume(&self, i: usize) {
        let Some(item) = self.shelf.item(i) else { return };
        self.held.borrow_mut()[self.order.get() as usize] = Some(item.path.clone());
        self.set_hint(&t!("enter opens · tab {} · ← → books · ↓ drawers · q quits", self.order.get().moved(1).name()));
        let facts = self.facts.borrow();
        let blocks = self.chapters(&item.path);
        let percent = item.percent.unwrap_or(0.0);
        let current = blocks.iter().find(|block| (block.start..block.end).contains(&percent)).filter(|_| item.percent.is_some());
        let left = current.zip(stats::pace(&facts.readings, Some(&item.key))).and_then(|(block, pace)| {
            // Words by size: opening every file for this would hold the shelf back.
            let mut book = Epub::open(&item.path).ok()?;
            let chapter = facts.state.position(&item.key).chapter.min(book.spine.len() - 1);
            let density = book.words(chapter) as f64 / book.sizes[chapter].max(1) as f64;
            let words = density * item.size as f64 * (block.end - percent) / 100.0;
            Some(stats::duration(stats::expected(words, 0.0, 0.0, pace).max(60.0)))
        });
        let several = blocks.len() > 1;
        let (right, under_right) = match (&left, item.percent) {
            (Some(left), _) => (t!("~{} left", left), if several { tr("in this chapter") } else { tr("to the end") }.to_owned()),
            (None, Some(percent)) => (format!("{percent:.0}%"), tr("read").into()),
            (None, None) => (tr("new").into(), String::new()),
        };
        let under = current.filter(|_| several).map_or(&item.author, |block| &block.name);
        self.write(&item.title, &right, under, &under_right);
        self.ruler.set_draw(move |pen, width, _| ruler::draw(pen, 0.0, width, 26.0, &blocks, percent, true));
        self.more.set_visible_child_name("ruler");
    }

    fn about_drawer(&self, i: usize) {
        self.set_hint(tr("enter opens the drawer · ← → drawers · ↑ books · q quits"));
        let facts = self.facts.borrow();
        let detail = self.drawers[i].detail.text();
        match i {
            0 => {
                let folder = library::tilde(&library::folder());
                let mut shelves: Vec<_> = facts.entries.iter().map(|e| if e.shelf.is_empty() { folder.as_str() } else { shelf_name(&e.shelf) }).collect();
                shelves.dedup();
                self.write(&detail, "", tr("every book, by shelf"), "");
                self.write_text(&shelves.join(" · "));
            }
            1 => {
                let counts = facts.entries.iter().map(|e| (facts.state.highlights(&e.key).len(), &e.title)).filter(|(n, _)| *n > 0);
                let counts: Vec<_> = counts.map(|(n, title)| t!("{} in {}", n, title)).collect();
                let title = match facts.entries.iter().map(|e| facts.state.highlights(&e.key).len()).sum() {
                    0 => tr("No highlights").into(),
                    n => plural(n, tr("highlight"), tr("highlights")).unwrap_or_default(),
                };
                let how = tr("while reading, v picks a passage and enter saves it");
                self.write(&title, "", if counts.is_empty() { how } else { "" }, "");
                if !counts.is_empty() {
                    self.under.set_text(&counts.join(", "));
                }
                self.write_text(&facts.quote.as_ref().map_or(String::new(), |quote| format!("“{}”\n— {}", quote.text, quote.title)));
            }
            2 => {
                let month = Period::this_month();
                let span = month.span();
                let totals = stats::totals(facts.readings.iter().filter(|r| span.contains(&r.at)));
                let (title, pace) = match totals.pages {
                    0 => (tr("Nothing read this month").into(), String::new()),
                    _ => (t!("{} in {}", stats::duration(totals.seconds), report::period_name(month)), report::pace_text(totals.pace)),
                };
                let sessions = plural(totals.sessions, tr("session"), tr("sessions")).unwrap_or_default();
                self.write(&title, "", &sessions, if totals.pace.is_some() { &pace } else { "" });
                let days = if let Period::Month(year, month) = month { crate::poster::days_in(year, month) } else { 31 };
                self.ruler.set_draw(move |pen, width, _| {
                    // A column a day.
                    let most = totals.days.values().copied().fold(600.0, f64::max);
                    let step = width / days as f32;
                    for day in 1..=days {
                        let tall = 44.0 * (totals.days.get(&day).copied().unwrap_or(0.0) / most) as f32;
                        let x = step * (day - 1) as f32;
                        pen.fill(x, 47.0, step - 4.0, 1.0, &pen.faint(0.5));
                        if tall > 0.0 {
                            pen.block(x, 48.0 - tall.max(3.0), step - 4.0, tall.max(3.0));
                        }
                    }
                });
                self.more.set_visible_child_name("ruler");
            }
            3 => {
                self.write(tr("Save an article"), "", tr("copy the address and press enter: text and images go into the box"), "");
                self.write_text("");
            }
            _ => {
                self.write(tr("Theme, type and margins"), "", &facts.settings, "");
                self.write_text("");
            }
        }
    }
}
