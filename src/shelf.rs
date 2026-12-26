//! The home's shelf: books as thick as they are long, and the articles in a box.

use std::{cell::{Cell, RefCell}, path::Path, path::PathBuf, rc::Rc};

use gtk4::{self as gtk, gdk, gio, glib, graphene, pango, prelude::*};

use crate::{lang::tr, dither::{self, dither}, epub::Epub, pen::{Canvas, Pattern, Pen}, theme::Theme};

/// Board the books stand on.
pub const BOARD: i32 = 28;
/// Room above the books for the ribbons.
pub const ABOVE: f32 = 12.0;
pub const SHADOW: f32 = 10.0;
const BOX_FRONT: i32 = 78;
/// How long a book takes to turn, in microseconds.
const TURN: f32 = 240_000.0;
const COATS: [Option<Pattern>; 7] = [
    Some(Pattern::Hatch), None, Some(Pattern::Columns), Some(Pattern::Dots), None, Some(Pattern::Lines), Some(Pattern::Gray),
];

/// What a volume of the shelf is made from.
#[derive(Clone, PartialEq)]
pub struct Item {
    pub title: String,
    pub author: String,
    pub path: PathBuf,
    pub key: String,
    pub percent: Option<f64>,
    pub size: u64,
    pub article: bool,
}

pub struct Volume {
    pub item: Item,
    pub button: gtk::Button,
    canvas: Canvas,
    coat: Cell<usize>,
    /// Share of the shelf's height it takes.
    tall: f32,
    thick: f32,
    height: Cell<f32>,
    /// From the spine, 0, to the cover, 1; and where it is turning to.
    open: Cell<f32>,
    target: Cell<f32>,
    turning: Cell<bool>,
    cover: RefCell<Option<gdk::Texture>>,
    /// Height the cover was last looked for at.
    sought: Cell<i32>,
    loading: Cell<bool>,
}

/// As big as fits; any width goes if it is -1.
pub fn cover_dots(path: &Path, theme: &Theme, width: i32, height: i32) -> Option<gdk::Texture> {
    let data = Epub::open(path).ok()?.cover()?;
    let image = dither::open(data, width, height)?;
    let [dark, light] = theme.tones();
    Some(dither(&image, dark, light))
}

/// The same without holding the interface back: a big cover takes some frames to open.
pub fn load_cover(path: &Path, theme: Theme, width: i32, height: i32, done: impl FnOnce(Option<gdk::Texture>) + 'static) {
    let path = path.to_owned();
    glib::spawn_future_local(async move {
        let cover = gio::spawn_blocking(move || cover_dots(&path, &theme, width, height)).await;
        done(cover.ok().flatten());
    });
}

/// A book seen from the front, with its shadow. Without a picture, its title makes the cover.
pub fn draw_face(pen: &Pen, cover: Option<&gdk::Texture>, title: &str, author: &str, wide: f32, height: f32) {
    let (tall, top) = (height - ABOVE, ABOVE);
    pen.pattern(Pattern::Gray, SHADOW, top + SHADOW, wide, tall - SHADOW);
    pen.fill(0.0, top, wide, tall, &pen.paper);
    match cover {
        Some(cover) => pen.snapshot.append_texture(cover, &graphene::Rect::new(0.0, top, wide, tall)),
        None => {
            pen.pattern(Pattern::Hatch, 0.0, top, wide, tall * 0.12);
            pen.paragraph(title, 18.0, top + tall * 0.12 + 20.0, wide - 36.0, 6, 24.0, true);
            pen.paragraph(author, 18.0, top + tall - 52.0, wide - 36.0, 1, 15.0, false);
        }
    }
}

/// How wide a cover is at some height.
pub fn cover_width(cover: Option<&gdk::Texture>, height: f32) -> f32 {
    cover.map_or(height * 0.7, |cover| height * cover.width() as f32 / cover.height().max(1) as f32).round()
}

/// The same book always looks the same.
fn hash(text: &str) -> usize {
    text.bytes().fold(2166136261u32, |hash, byte| (hash ^ u32::from(byte)).wrapping_mul(16777619)) as usize
}

/// From 46 for a short book to 140 for a very long one.
fn thickness(size: u64) -> f32 {
    46.0 + 94.0 * (size as f32 / 3_000_000.0).min(1.0).powf(0.6)
}

/// Neighbors with the same coat would look like one thick book.
fn coat(title: &str, before: Option<usize>) -> usize {
    let coat = hash(title) % COATS.len();
    if before.is_some_and(|before| COATS[before] == COATS[coat]) { (coat + 1) % COATS.len() } else { coat }
}

impl Volume {
    fn new(item: Item, before: Option<usize>) -> Rc<Self> {
        let canvas = Canvas::new(10, 10);
        canvas.set_valign(gtk::Align::End);
        let button = gtk::Button::builder().child(&canvas).valign(gtk::Align::End).css_classes(["volume"]).build();
        button.update_property(&[gtk::accessible::Property::Label(&item.title)]);
        let step = (hash(&item.title) / 7 % 5) as f32;
        let volume = Rc::new(Volume {
            tall: if item.article { 0.7 + 0.045 * step } else { 0.86 + 0.035 * step },
            thick: if item.article { 32.0 } else { thickness(item.size) },
            coat: Cell::new(coat(&item.title, before)),
            item, button, canvas,
            height: Cell::new(0.0),
            open: Cell::new(0.0),
            target: Cell::new(0.0),
            turning: Cell::new(false),
            cover: RefCell::default(),
            sought: Cell::new(0),
            loading: Cell::new(false),
        });
        let weak = Rc::downgrade(&volume);
        volume.canvas.set_draw(move |pen, width, height| {
            weak.upgrade().inspect(|volume| volume.draw(pen, width, height));
        });
        let canvas = volume.canvas.clone();
        volume.button.connect_has_focus_notify(move |_| canvas.queue_draw());
        volume
    }

    /// Angle of the turn: slow at both ends.
    fn angle(&self) -> f32 {
        let open = self.open.get();
        open * open * (3.0 - 2.0 * open) * std::f32::consts::FRAC_PI_2
    }

    fn cover_width(&self) -> f32 {
        cover_width(self.cover.borrow().as_ref(), self.height.get())
    }

    fn fit(&self) {
        let height = self.height.get();
        let width = if self.item.article {
            self.thick
        } else {
            let angle = self.angle();
            self.thick * angle.cos() + (self.cover_width() + SHADOW) * angle.sin()
        };
        self.canvas.set_size_request(width.round() as i32, (height + ABOVE) as i32);
        self.canvas.queue_draw();
    }

    /// The old cover stretches to the new height until one drawn for it arrives.
    fn set_height(self: &Rc<Self>, height: f32) {
        if self.height.replace(height) != height {
            if self.target.get() > 0.0 {
                // The first one has nothing to show meanwhile.
                if self.sought.get() == 0 { self.load_cover_now() } else { self.load_cover() }
            }
            self.fit();
        }
    }

    /// Where to look for the cover and how tall, if it wasn't done yet.
    fn missing_cover(&self) -> Option<(&Path, i32)> {
        let height = self.height.get() as i32;
        (!self.item.article && !self.loading.get() && height > 0 && self.sought.get() != height).then_some((self.item.path.as_path(), height))
    }

    fn load_cover_now(&self) {
        if let Some((path, height)) = self.missing_cover() {
            self.cover.replace(cover_dots(path, &Theme::load(), -1, height));
            self.sought.set(height);
        }
    }

    fn load_cover(self: &Rc<Self>) {
        let Some((path, height)) = self.missing_cover() else { return };
        self.loading.set(true);
        let weak = Rc::downgrade(self);
        load_cover(path, Theme::load(), -1, height, move |cover| {
            let Some(volume) = weak.upgrade() else { return };
            volume.cover.replace(cover);
            volume.sought.set(height);
            volume.loading.set(false);
            volume.fit();
            // The window may have changed size meanwhile.
            volume.load_cover();
        });
    }

    /// The same as `turn`, at once.
    fn set_open(&self, open: bool) {
        if !self.item.article {
            let open = if open { 1.0 } else { 0.0 };
            self.target.set(open);
            self.open.set(open);
            self.fit();
        }
    }

    /// Turns to show the cover or the spine.
    fn turn(self: &Rc<Self>, open: bool, moved: impl Fn() + 'static) {
        if self.item.article {
            return;
        }
        if open {
            self.load_cover();
        }
        self.target.set(if open { 1.0 } else { 0.0 });
        if !self.canvas.settings().is_gtk_enable_animations() || !self.canvas.is_mapped() {
            self.open.set(self.target.get());
            self.fit();
            return moved();
        }
        if self.turning.replace(true) {
            return;
        }
        let (weak, last) = (Rc::downgrade(self), Cell::new(None));
        self.canvas.add_tick_callback(move |_, clock| {
            let Some(volume) = weak.upgrade() else { return glib::ControlFlow::Break };
            let now = clock.frame_time();
            let step = (now - last.replace(Some(now)).unwrap_or(now)) as f32 / TURN;
            if volume.loading.get() && volume.sought.get() == 0 && volume.target.get() > 0.0 {
                return glib::ControlFlow::Continue;
            }
            let (open, target) = (volume.open.get(), volume.target.get());
            volume.open.set(if target > open { (open + step).min(target) } else { (open - step).max(target) });
            volume.fit();
            moved();
            if volume.open.get() != target {
                return glib::ControlFlow::Continue;
            }
            volume.turning.set(false);
            glib::ControlFlow::Break
        });
    }

    fn draw(&self, pen: &Pen, width: f32, height: f32) {
        if self.item.article {
            return self.draw_article(pen, width, height);
        }
        let angle = self.angle();
        let spine = self.thick * angle.cos();
        let snapshot = &pen.snapshot;
        if spine > 1.0 {
            snapshot.save();
            snapshot.scale(angle.cos(), 1.0);
            self.draw_spine(pen, height, self.open.get() == 0.0);
            snapshot.restore();
        }
        if width - spine > 1.0 {
            snapshot.save();
            snapshot.translate(&graphene::Point::new(spine, 0.0));
            snapshot.scale(angle.sin(), 1.0);
            self.draw_cover(pen, height);
            snapshot.restore();
        }
    }

    fn draw_spine(&self, pen: &Pen, height: f32, still: bool) {
        let (wide, focused) = (self.thick - 5.0, self.button.has_focus());
        let tall = ((height - ABOVE) * self.tall).round();
        let top = height - tall;
        // In a low window the title takes the place of the bands at the foot.
        let low = tall < 250.0;
        pen.fill(0.0, top, wide, tall, &pen.paper);
        COATS[self.coat.get()].inspect(|coat| pen.pattern(*coat, 0.0, top, wide, tall));
        pen.frame(0.0, top, wide, tall, if focused { 4.0 } else { 2.0 });
        let bands = [(16.0, 2.0), (22.0, 1.0), (tall - 46.0, 1.0), (tall - 41.0, 2.0)];
        for (y, line) in bands.into_iter().take(if low { 2 } else { 4 }) {
            pen.block(0.0, top + y, wide, line);
        }
        let read = self.item.percent.unwrap_or(0.0) as f32 / 100.0;
        let ribbon = if self.item.percent.is_some() { 12.0 } else { 0.0 };
        let (room, space) = (tall - if low { 58.0 } else { 106.0 }, wide - ribbon - 16.0);
        // Letters squeezed by the turn leave marks behind on the screen.
        if room > 40.0 && still {
            let title = self.spine_title(pen, room, space);
            let (long, across) = title.pixel_size();
            let (long, across) = (long as f32, across as f32);
            let (x, y) = ((wide - ribbon) / 2.0, top + 42.0);
            if COATS[self.coat.get()].is_some() {
                pen.fill(x - across / 2.0 - 4.0, y - 9.0, across + 8.0, long + 18.0, &pen.paper);
                pen.frame(x - across / 2.0 - 4.0, y - 9.0, across + 8.0, long + 18.0, 1.0);
            }
            pen.put_down(&title, x + across / 2.0, y);
        }
        if ribbon > 0.0 {
            draw_ribbon(pen, wide - 13.0, top - 8.0, 7.0, 14.0 + (tall - 22.0) * read);
        }
    }

    /// The largest letters that fit the spine.
    fn spine_title(&self, pen: &Pen, room: f32, space: f32) -> pango::Layout {
        let mut size = 22.0;
        loop {
            let layout = pen.layout(&self.item.title, size, true);
            layout.set_width((room * pango::SCALE as f32) as i32);
            layout.set_wrap(pango::WrapMode::Word);
            layout.set_spacing(-pango::SCALE);
            layout.set_ellipsize(pango::EllipsizeMode::End);
            let line = size * pen.scale * 1.15;
            layout.set_height(-((space / line) as i32).clamp(1, 3));
            let (long, across) = layout.pixel_size();
            if size <= 10.0 || (!layout.is_ellipsized() && across as f32 <= space && long as f32 <= room) {
                return layout;
            }
            size -= 1.0;
        }
    }

    fn draw_cover(&self, pen: &Pen, height: f32) {
        let (wide, tall, top) = (self.cover_width(), height - ABOVE, ABOVE);
        draw_face(pen, self.cover.borrow().as_ref(), &self.item.title, &self.item.author, wide, height);
        pen.frame(0.0, top, wide, tall, if self.button.has_focus() { 4.0 } else { 2.0 });
        if self.item.percent.is_some() {
            draw_ribbon(pen, wide - 46.0, 0.0, 20.0, 62.0);
        }
    }

    fn draw_article(&self, pen: &Pen, width: f32, height: f32) {
        let tall = ((height - ABOVE) * self.tall).round();
        // The one in hand comes out of the box a little.
        let focused = self.button.has_focus();
        let top = height - tall - if focused { ABOVE } else { 0.0 };
        let wide = width - 5.0;
        let turned = pen.inverted();
        let pen = if focused { &turned } else { pen };
        pen.fill(0.0, top, wide, height - top, &pen.paper);
        pen.frame(0.0, top, wide, height - top + 4.0, 2.0);
        let room = height - top - BOX_FRONT as f32 - 26.0;
        if room > 30.0 {
            let title = pen.layout(&self.item.title, 14.0, false);
            title.set_width((room * pango::SCALE as f32) as i32);
            title.set_ellipsize(pango::EllipsizeMode::End);
            pen.put_down(&title, (wide + title.pixel_size().1 as f32) / 2.0, top + 14.0);
        }
    }
}

/// The board the books stand on, with its shadow.
pub fn draw_board(pen: &Pen, y: f32, width: f32) {
    pen.block(0.0, y, width, 13.0);
    pen.pattern(Pattern::Gray, 0.0, y + 13.0, width, 9.0);
    pen.pattern(Pattern::Fine, 0.0, y + 22.0, width, 6.0);
}

/// A ribbon that hangs down to where the reading is.
pub fn draw_ribbon(pen: &Pen, x: f32, y: f32, width: f32, height: f32) {
    let ends = |x: f32, y: f32, width: f32, height: f32| {
        [(x, y), (x + width, y), (x + width, y + height), (x + width / 2.0, y + height - width * 0.5), (x, y + height)]
    };
    pen.shape(&ends(x - 2.0, y, width + 4.0, height + 3.0), &pen.paper);
    pen.shape(&ends(x, y, width, height), &pen.ink);
}

pub struct Shelf {
    pub widget: gtk::Overlay,
    scroll: gtk::ScrolledWindow,
    row: gtk::Box,
    volumes: RefCell<Vec<Rc<Volume>>>,
    size: Cell<(i32, i32)>,
    front: Cell<usize>,
    resized: RefCell<Option<Box<dyn Fn()>>>,
}

impl Shelf {
    pub fn new() -> Rc<Self> {
        let board = Canvas::new(-1, 140);
        board.set_vexpand(true);
        board.set_draw(|pen, width, height| {
            draw_board(pen, height - BOARD as f32, width);
        });
        let row = gtk::Box::builder().valign(gtk::Align::End).css_classes(["volumes"]).build();
        let scroll = gtk::ScrolledWindow::builder()
            .child(&row)
            .hscrollbar_policy(gtk::PolicyType::External)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .margin_bottom(BOARD)
            .build();
        let widget = gtk::Overlay::builder().child(&board).build();
        widget.add_overlay(&scroll);
        let shelf = Rc::new(Shelf {
            widget, scroll, row,
            volumes: RefCell::default(),
            size: Cell::new((0, 0)),
            front: Cell::new(0),
            resized: RefCell::default(),
        });
        let weak = Rc::downgrade(&shelf);
        board.connect_resized(move |width, height| {
            let Some(shelf) = weak.upgrade() else { return };
            if shelf.size.replace((width, height)) != (width, height) {
                // Sizes can't change in the middle of handing them out.
                glib::idle_add_local_once(move || {
                    shelf.fit();
                    shelf.resized.borrow().iter().for_each(|resized| resized());
                });
            }
        });
        shelf
    }

    pub fn connect_resized(&self, resized: impl Fn() + 'static) {
        self.resized.replace(Some(Box::new(resized)));
    }

    /// The books fall on the board, one after the other.
    pub fn arrive(&self) {
        self.row.add_css_class("arriving");
        let row = self.row.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(1500), move || row.remove_css_class("arriving"));
    }

    fn fit(&self) {
        let height = (self.size.get().1 - BOARD) as f32 - ABOVE - 6.0;
        // Covers wider than this would leave no shelf to see.
        self.volumes.borrow().iter().for_each(|volume| volume.set_height(height.clamp(60.0, 430.0)));
    }

    /// `chosen` hears of each volume that gets the focus, and `opened` of the ones to open.
    pub fn fill(self: &Rc<Self>, items: Vec<Item>, front: usize, chosen: impl Fn(usize) + Clone + 'static, opened: impl Fn(usize) + Clone + 'static) {
        while let Some(child) = self.row.first_child() {
            child.unparent();
        }
        let articles = gtk::Box::builder().css_classes(["articles"]).build();
        let mut volumes: Vec<Rc<Volume>> = vec![];
        for item in items {
            let volume = Volume::new(item, volumes.last().map(|before| before.coat.get()));
            let (weak, chosen, opened) = (Rc::downgrade(self), chosen.clone(), opened.clone());
            volume.button.connect_has_focus_notify(move |button| {
                let Some(shelf) = weak.upgrade().filter(|_| button.has_focus()) else { return };
                if let Some(i) = shelf.place(button) {
                    shelf.bring(i);
                    chosen(i);
                }
            });
            let weak = Rc::downgrade(self);
            volume.button.connect_clicked(move |button| {
                weak.upgrade().and_then(|shelf| shelf.place(button)).inspect(|i| opened(*i));
            });
            if volume.item.article { articles.append(&volume.button) } else { self.row.append(&volume.button) }
            volumes.push(volume);
        }
        if articles.first_child().is_some() {
            let front = Canvas::new(-1, BOX_FRONT);
            front.set_valign(gtk::Align::End);
            front.set_can_target(false);
            front.set_draw(|pen, width, height| {
                pen.fill(0.0, 0.0, width, height, &pen.paper);
                pen.frame(0.0, 0.0, width, height + 4.0, 2.0);
                let mut name = pen.layout(tr("Articles"), 17.0, true);
                if name.pixel_size().0 as f32 + 44.0 > width {
                    name = pen.layout(tr("Art."), 15.0, true);
                }
                let (wide, tall) = (name.pixel_size().0 as f32, name.pixel_size().1 as f32);
                let (x, y) = ((width - wide) / 2.0, (height - tall) / 2.0);
                pen.frame(x - 12.0, y - 7.0, wide + 24.0, tall + 14.0, 1.0);
                pen.put(&name, x, y, &pen.ink);
            });
            let holder = gtk::Overlay::builder()
                .child(&articles).halign(gtk::Align::End).valign(gtk::Align::End).hexpand(true).css_classes(["holder"]).build();
            holder.add_overlay(&front);
            self.row.append(&holder);
        }
        self.volumes.replace(volumes);
        self.front.set(front);
        self.fit();
        self.volumes.borrow().get(front).inspect(|front| {
            front.load_cover_now();
            front.set_open(true);
        });
        self.scroll.hadjustment().set_value(0.0);
        self.show_front_soon();
    }

    /// Puts the same volumes in another order, with their covers, and turns one to the front.
    pub fn arrange<K: Ord>(self: &Rc<Self>, key: impl Fn(&Item) -> K, front: usize) {
        self.volumes.borrow_mut().sort_by_cached_key(|volume| key(&volume.item));
        let volumes = self.volumes.borrow().clone();
        let mut before = None;
        for (i, volume) in volumes.iter().enumerate() {
            let coat = coat(&volume.item.title, before);
            if volume.coat.replace(coat) != coat {
                volume.canvas.queue_draw();
            }
            before = Some(coat);
            if i != front && volume.target.get() > 0.0 {
                volume.set_open(false);
            }
        }
        // Each one to the start, from the last: the box of articles stays at the end.
        for volume in volumes.iter().rev() {
            volume.button.parent().and_downcast::<gtk::Box>().inspect(|row| row.reorder_child_after(&volume.button, gtk::Widget::NONE));
        }
        if let Some(volume) = volumes.get(front) {
            // Without its cover yet, it turns when the cover arrives.
            if volume.sought.get() > 0 {
                volume.set_open(true);
            }
            self.front.set(front);
            self.bring(front);
        }
        self.show_front_soon();
    }

    fn place(&self, button: &gtk::Button) -> Option<usize> {
        self.volumes.borrow().iter().position(|volume| volume.button == *button)
    }

    /// Volumes that just moved only have a place after the next frame.
    fn show_front_soon(self: &Rc<Self>) {
        let (weak, frames) = (Rc::downgrade(self), Cell::new(0));
        self.row.add_tick_callback(move |_, _| {
            if frames.replace(frames.get() + 1) == 0 {
                return glib::ControlFlow::Continue;
            }
            weak.upgrade().inspect(|shelf| shelf.show_front());
            glib::ControlFlow::Break
        });
    }

    /// Turns the book to the front, and the one that was there back.
    fn bring(self: &Rc<Self>, i: usize) {
        let volumes = self.volumes.borrow();
        let before = self.front.replace(i);
        if let Some(before) = volumes.get(before).filter(|_| before != i) {
            before.turn(false, || ());
        }
        let shelf = Rc::downgrade(self);
        volumes[i].turn(true, move || {
            shelf.upgrade().inspect(|shelf| shelf.show_front());
        });
        self.show_front();
        // The next ones are ready when their turn comes.
        volumes.iter().take(i + 3).skip(i.saturating_sub(2)).for_each(|volume| volume.load_cover());
    }

    /// Scrolls just enough for the front one to be in sight.
    fn show_front(&self) {
        let volumes = self.volumes.borrow();
        let Some(place) = volumes.get(self.front.get()).and_then(|volume| volume.button.compute_bounds(&self.row)) else { return };
        let scroll = self.scroll.hadjustment();
        let (from, to) = (f64::from(place.x()) - 48.0, f64::from(place.x() + place.width()) + 48.0);
        if from < scroll.value() {
            scroll.set_value(from);
        } else if to > scroll.value() + scroll.page_size() {
            scroll.set_value((to - scroll.page_size()).min(from));
        }
    }

    /// The book at `path` and the first of the others in any colors, for a sample. The cover comes in black and white, with the theme to dye it.
    pub fn draw_in(&self, pen: &Pen, path: &Path, cover: Option<(&gdk::Texture, &Theme)>, width: f32, height: f32) {
        let mut x = 0.0;
        let volumes = self.volumes.borrow();
        let (front, others): (Vec<_>, Vec<_>) = volumes.iter().filter(|volume| !volume.item.article).partition(|volume| volume.item.path == path);
        for (i, volume) in front.into_iter().chain(others).enumerate() {
            if x > width {
                break;
            }
            pen.snapshot.save();
            pen.snapshot.translate(&graphene::Point::new(x, 0.0));
            if i == 0 {
                let wide = cover_width(cover.map(|(cover, _)| cover), height - ABOVE);
                draw_face(pen, None, &volume.item.title, &volume.item.author, wide, height);
                if let Some((cover, theme)) = cover {
                    let [dark, light] = theme.tones().map(|tone| tone.map(|part| f32::from(part) / 255.0));
                    let [r, g, b]: [f32; 3] = std::array::from_fn(|i| light[i] - dark[i]);
                    #[rustfmt::skip]
                    let dye = graphene::Matrix::from_float([r, 0.0, 0.0, 0.0,  0.0, g, 0.0, 0.0,  0.0, 0.0, b, 0.0,  0.0, 0.0, 0.0, 1.0]);
                    pen.snapshot.push_color_matrix(&dye, &graphene::Vec4::new(dark[0], dark[1], dark[2], 0.0));
                    pen.snapshot.append_texture(cover, &graphene::Rect::new(0.0, ABOVE, wide, height - ABOVE));
                    pen.snapshot.pop();
                }
                pen.frame(0.0, ABOVE, wide, height - ABOVE, 2.0);
                x += wide + SHADOW + 4.0;
            } else {
                volume.draw_spine(pen, height, true);
                x += volume.thick + 4.0;
            }
            pen.snapshot.restore();
        }
    }

    pub fn item(&self, i: usize) -> Option<Item> {
        self.volumes.borrow().get(i).map(|volume| volume.item.clone())
    }

    /// Focuses the front one, or one at some distance from it; false if there is none.
    pub fn focus(&self, step: isize) -> bool {
        let last = self.volumes.borrow().len().saturating_sub(1);
        let button = self.volumes.borrow().get(self.front.get().saturating_add_signed(step).min(last)).map(|volume| volume.button.clone());
        button.is_some_and(|button| button.grab_focus())
    }

    pub fn take(&self, i: usize) {
        let button = self.volumes.borrow().get(i).map(|volume| volume.button.clone());
        button.inspect(|button| {
            button.grab_focus();
        });
    }

    pub fn has_focus(&self) -> bool {
        self.widget.focus_child().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn longer_books_are_thicker_up_to_a_point() {
        let sizes = [0, 100_000, 600_000, 3_000_000, 90_000_000].map(thickness);
        assert!(sizes.is_sorted() && sizes[0] == 46.0 && sizes[4] == 140.0, "{sizes:?}");
    }
}
