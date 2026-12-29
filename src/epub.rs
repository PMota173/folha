use std::{collections::{HashMap, HashSet}, fs::File, io::Read, path::Path, sync::Arc};

use gtk4::glib;
use roxmltree::{Document, ParsingOptions};
use zip::ZipArchive;

use crate::lang::tr;

type Result<T> = std::result::Result<T, String>;

/// No real book has a single file this big; a zip bomb does.
const MAX_ENTRY: u64 = 256 * 1024 * 1024;
/// The same for the files folha reads itself. The biggest real ones have some 2 MB.
const MAX_TEXT: u64 = 16 * 1024 * 1024;
/// And for the files listed in a book, the length of their paths and of the names it gives, which are copied many times.
const MAX_FILES: usize = 20_000;
const MAX_PATH: usize = 1000;
const MAX_NAME: usize = 1000;
/// The whole Bible has 31,102 verses.
const MAX_HEADINGS: usize = 40_000;
/// Tags and pieces of text in a file; each takes about a hundred bytes.
const MAX_NODES: u32 = 1_000_000;

/// A line of the table of contents.
pub struct Heading {
    pub title: String,
    pub depth: usize,
    pub chapter: usize,
    /// Element inside the chapter; empty for its start.
    pub id: String,
}

/// A chapter as the reader sees it, which may be split in several files.
pub struct Part {
    pub name: String,
    pub files: std::ops::RangeInclusive<usize>,
}

/// How deep in the contents the chapters are: one level down in books in parts, or with all of them under its title.
pub fn chapter_depth(title: &str, headings: &[Heading]) -> usize {
    let in_parts = headings.iter().any(|h| h.depth == 0 && {
        let title = h.title.to_lowercase();
        title.starts_with("part ") || title.starts_with("parte ")
    });
    let of = |depth: usize| headings.iter().filter(move |h| h.depth == depth).count();
    let parents: Vec<_> = headings.windows(2).filter(|pair| pair[0].depth == 0 && pair[1].depth == 1).map(|pair| &pair[0].title).collect();
    let under_title = matches!(parents[..], [parent] if parent.to_lowercase() == title.to_lowercase());
    usize::from(in_parts || (under_title && of(1) > of(0)))
}

/// Groups the files by the main headings of the contents.
pub fn parts(title: &str, headings: &[Heading], files: usize) -> Vec<Part> {
    let depth = chapter_depth(title, headings);
    let mut starts: Vec<(usize, &str)> = vec![];
    if files > 1 {
        for heading in headings.iter().filter(|h| h.depth <= depth) {
            if starts.last().is_none_or(|(file, _)| *file < heading.chapter) {
                starts.push((heading.chapter, &heading.title));
            }
        }
    }
    if starts.first().is_none_or(|(file, _)| *file > 0) {
        starts.insert(0, (0, title));
    }
    let ends = starts.iter().skip(1).map(|(file, _)| file - 1).chain([files - 1]);
    starts.iter().zip(ends).map(|((file, name), end)| Part { name: (*name).into(), files: *file..=end }).collect()
}

/// Words outside the tags.
fn count_words(xml: &str) -> usize {
    let body = xml.find("<body").map_or(xml, |i| &xml[i..]);
    body.split('<').map(|piece| piece.split_once('>').map_or("", |(_, text)| text)).flat_map(str::split_whitespace).count()
}

pub struct Epub {
    zip: ZipArchive<File>,
    mimes: HashMap<String, String>,
    pub title: String,
    pub author: String,
    cover: Option<String>,
    /// EPUB 3 table of contents, and the EPUB 2 one.
    nav: Option<String>,
    ncx: Option<String>,
    /// Identifies the book even if the file is renamed or moved to another shelf.
    pub key: String,
    /// Paths inside the zip, in reading order.
    pub spine: Vec<String>,
    /// Uncompressed size of each chapter, used to weigh the progress.
    pub sizes: Vec<u64>,
    /// What `survey` found in each file, which can be in the reading order many times.
    surveys: HashMap<String, Arc<Survey>>,
}

/// Words in a chapter, and where its figures are, from 0 to 1.
pub type Survey = (usize, Vec<f64>);

/// A few kilobytes of these can take gigabytes, or minutes, once read: entities that repeat each other, many namespaces,
/// which are copied to every tag inside, and thousands of attributes in a tag, compared in pairs.
fn swells(xml: &str) -> bool {
    let mut prefixes = HashSet::new();
    let crowded = |piece: &str| {
        let mut quote = None;
        let mut attributes = 0;
        for byte in piece.bytes() {
            match (quote, byte) {
                (None, b'>') => break,
                (None, b'=') => attributes += 1,
                (None, b'"' | b'\'') => quote = Some(byte),
                (Some(open), _) if open == byte => quote = None,
                _ => {}
            }
        }
        attributes > 1000
    };
    xml.contains("<!ENTITY")
        || xml.split("xmlns").skip(1).any(|rest| {
            prefixes.insert(rest.split(|c: char| c == '=' || c.is_whitespace()).next());
            prefixes.len() > 64
        })
        || xml.split('<').any(crowded)
}

fn parse(xml: &str) -> std::result::Result<Document<'_>, roxmltree::Error> {
    if swells(xml) {
        return Err(roxmltree::Error::NodesLimitReached);
    }
    let options = ParsingOptions { allow_dtd: true, nodes_limit: MAX_NODES, ..Default::default() };
    Document::parse_with_options(xml, options)
}

fn unescape(href: &str) -> String {
    glib::Uri::unescape_string(href, None).map_or_else(|| href.to_owned(), Into::into)
}

/// Resolves an href against the folder of the file that mentions it.
fn resolve(base: &str, href: &str) -> String {
    let mut parts: Vec<&str> = base.split('/').collect();
    parts.pop();
    let href = unescape(href.split('#').next().unwrap_or_default());
    for part in href.split('/') {
        match part {
            "" | "." => {}
            ".." => drop(parts.pop()),
            part => parts.push(part),
        }
    }
    parts.join("/")
}

impl Epub {
    pub fn open(path: &Path) -> Result<Self> {
        let file = File::open(path).map_err(|e| t!("I couldn't open the file: {}", e))?;
        let zip = ZipArchive::new(file).map_err(|e| t!("not a valid EPUB: {}", e))?;
        let mut book = Epub {
            zip,
            mimes: HashMap::new(),
            title: String::new(),
            author: String::new(),
            cover: None,
            nav: None,
            ncx: None,
            key: String::new(),
            spine: vec![],
            sizes: vec![],
            surveys: HashMap::new(),
        };

        let container = book.text("META-INF/container.xml")?;
        let container = parse(&container).map_err(|e| t!("{} is invalid: {}", "container.xml", e))?;
        let opf_path = container
            .descendants()
            .find(|n| n.tag_name().name() == "rootfile")
            .and_then(|n| n.attribute("full-path"))
            .filter(|path| path.len() <= MAX_PATH)
            .ok_or(tr("container.xml doesn't point to the book"))?;

        let opf = book.text(opf_path)?;
        let opf = parse(&opf).map_err(|e| t!("{} is invalid: {}", opf_path, e))?;
        let field = |name: &str| {
            opf.descendants()
                .find(|n| n.tag_name().name() == name)
                .and_then(|n| n.text())
                .map(|t| t.trim().chars().take(MAX_NAME).collect::<String>())
                .filter(|t| !t.is_empty())
        };
        let file_name = path.file_stem().unwrap_or_default().to_string_lossy();
        book.title = field("title").unwrap_or_else(|| file_name.clone().into_owned());
        book.author = field("creator").unwrap_or_default();
        // The title goes along because converters repeat identifiers across books.
        let id = field("identifier").unwrap_or_else(|| file_name.into_owned());
        book.key = format!("{id}|{}", book.title);

        // EPUB 2 names the cover's id in a <meta>; EPUB 3 marks the item itself.
        let cover_id = opf
            .descendants()
            .find(|n| n.tag_name().name() == "meta" && n.attribute("name") == Some("cover"))
            .and_then(|n| n.attribute("content"));
        let mut by_id = HashMap::new();
        let many = |name: &str| opf.descendants().filter(|n| n.tag_name().name() == name).nth(MAX_FILES).is_some();
        if many("item") || many("itemref") {
            return Err(t!("{} is too big", opf_path));
        }
        for item in opf.descendants().filter(|n| n.tag_name().name() == "item") {
            let Some(href) = item.attribute("href") else { continue };
            let full = resolve(opf_path, href);
            if full.len() > MAX_PATH {
                continue;
            }
            let has = |property: &str| {
                item.attribute("properties").is_some_and(|p| p.split_whitespace().any(|p| p == property))
            };
            if has("nav") {
                book.nav = Some(full.clone());
            }
            if item.attribute("media-type") == Some("application/x-dtbncx+xml") {
                book.ncx = Some(full.clone());
            }
            if has("cover-image") || (book.cover.is_none() && cover_id.is_some() && item.attribute("id") == cover_id) {
                book.cover = Some(full.clone());
            }
            if let Some(mime) = item.attribute("media-type") {
                book.mimes.insert(full.clone(), mime.to_owned());
            }
            if let Some(id) = item.attribute("id") {
                by_id.insert(id, full);
            }
        }
        for itemref in opf.descendants().filter(|n| n.tag_name().name() == "itemref") {
            let Some(path) = itemref.attribute("idref").and_then(|id| by_id.get(id)) else { continue };
            let Ok(size) = book.zip.by_name(path).map(|f| f.size()) else { continue };
            book.spine.push(path.clone());
            book.sizes.push(size);
        }
        if book.spine.is_empty() {
            return Err(tr("the book has no chapters").into());
        }
        if book.has_drm() {
            return Err(tr("this book has DRM and can't be opened").into());
        }
        Ok(book)
    }

    /// encryption.xml alone isn't DRM: books also list obfuscated fonts there.
    fn has_drm(&mut self) -> bool {
        const LIST: &str = "META-INF/encryption.xml";
        if self.zip.by_name(LIST).is_err() {
            return false;
        }
        // One too big to read is not a list of fonts.
        let Ok(xml) = self.text(LIST) else { return true };
        let doc = match parse(&xml) {
            Ok(doc) => doc,
            Err(e) => return matches!(e, roxmltree::Error::NodesLimitReached),
        };
        let spine: HashSet<&String> = self.spine.iter().collect();
        doc.descendants()
            .filter(|n| n.tag_name().name() == "CipherReference")
            .filter_map(|n| n.attribute("URI"))
            .any(|uri| spine.contains(&unescape(uri)))
    }

    fn bytes(&mut self, path: &str, most: u64) -> Result<Vec<u8>> {
        let entry = self.zip.by_name(path).map_err(|_| t!("{} is missing from the book", path))?;
        let mut data = vec![];
        entry
            .take(most + 1)
            .read_to_end(&mut data)
            .map_err(|e| t!("{} is damaged: {}", path, e))?;
        if data.len() as u64 > most {
            return Err(t!("{} is too big", path));
        }
        Ok(data)
    }

    pub fn cover(&mut self) -> Option<Vec<u8>> {
        let path = self.cover.clone()?;
        self.bytes(&path, MAX_ENTRY).ok()
    }

    fn text(&mut self, path: &str) -> Result<String> {
        let data = self.bytes(path, MAX_TEXT)?;
        let text = String::from_utf8_lossy(&data);
        Ok(text.trim_start_matches('\u{feff}').to_owned())
    }

    /// A file of the book and the type to serve it as.
    pub fn resource(&mut self, path: &str) -> Result<(Vec<u8>, String)> {
        let data = self.bytes(path, MAX_ENTRY)?;
        let mut mime = self.mimes.get(path).cloned().unwrap_or_else(|| {
            let (kind, _) = gtk4::gio::content_type_guess(Some(path), None::<&[u8]>);
            gtk4::gio::content_type_get_mime_type(&kind)
                .map_or_else(|| "application/octet-stream".into(), Into::into)
        });
        // WebKit shows an error page for broken XHTML; its HTML parser forgives it.
        if mime == "application/xhtml+xml" && !well_formed(&String::from_utf8_lossy(&data)) {
            mime = "text/html".into();
        }
        Ok((data, mime))
    }

    pub fn survey(&mut self, chapter: usize) -> Arc<Survey> {
        let path = self.spine[chapter].clone();
        if let Some(survey) = self.surveys.get(&path) {
            return survey.clone();
        }
        let xml = self.text(&path).unwrap_or_default();
        let figures = xml.match_indices("<img").chain(xml.match_indices("<image")).take(1000);
        let survey = Arc::new((count_words(&xml), figures.map(|(at, _)| at as f64 / xml.len() as f64).collect()));
        self.surveys.insert(path, survey.clone());
        survey
    }

    pub fn words(&mut self, chapter: usize) -> usize {
        self.survey(chapter).0
    }

    pub fn contents(&mut self) -> Vec<Heading> {
        for path in [self.nav.clone(), self.ncx.clone()].into_iter().flatten() {
            let headings = self.text(&path).map(|xml| headings(&path, &xml, &self.spine)).unwrap_or_default();
            if !headings.is_empty() {
                return headings;
            }
        }
        vec![]
    }

    /// How much of the book is read, from 0 to 1.
    pub fn progress(&self, chapter: usize, fraction: f64) -> f64 {
        let total: u64 = self.sizes.iter().sum();
        let before: u64 = self.sizes[..chapter].iter().sum();
        (before as f64 + self.sizes[chapter] as f64 * fraction) / total.max(1) as f64
    }
}

/// Reads either kind of table of contents, skipping what points outside the reading order.
fn headings(path: &str, xml: &str, spine: &[String]) -> Vec<Heading> {
    let Ok(doc) = parse(xml) else { return vec![] };
    let named = |name: &'static str| move |n: &roxmltree::Node| n.tag_name().name() == name;
    let mut chapters = HashMap::new();
    for (i, path) in spine.iter().enumerate() {
        chapters.entry(path.as_str()).or_insert(i);
    }
    // Links inside links would each take all the text, and count all the levels above.
    const NEAR: usize = 1000;
    let words = |node: roxmltree::Node| {
        let text: String = node.descendants().take(NEAR).filter(|n| n.is_text()).filter_map(|n| n.text()).flat_map(str::chars).take(5 * MAX_NAME).collect();
        text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_NAME).collect()
    };
    let heading = |name: roxmltree::Node, href: &str, depth: &dyn Fn() -> usize| {
        let file = resolve(path, href);
        let chapter = *chapters.get(file.as_str())?;
        let id = unescape(href.split_once('#').map_or("", |(_, id)| id));
        Some(Heading { title: words(name), depth: depth(), chapter, id }).filter(|h| !h.title.is_empty())
    };
    let nav = doc
        .descendants()
        .filter(named("nav"))
        .find(|n| n.attributes().any(|a| a.name() == "type" && a.value().split_whitespace().any(|t| t == "toc")))
        .or_else(|| doc.descendants().find(named("nav")));
    if let Some(nav) = nav {
        return nav
            .descendants()
            .filter(named("a"))
            .filter_map(|a| {
                let depth = || a.ancestors().take(NEAR).take_while(|n| *n != nav).filter(named("ol")).count().saturating_sub(1);
                heading(a, a.attribute("href")?, &depth)
            })
            .take(MAX_HEADINGS)
            .collect();
    }
    doc.descendants()
        .filter(named("navPoint"))
        .filter_map(|point| {
            let label = point.children().find(named("navLabel"))?;
            let href = point.children().find(named("content"))?.attribute("src")?;
            heading(label, href, &|| point.ancestors().skip(1).take(NEAR).filter(named("navPoint")).count())
        })
        .take(MAX_HEADINGS)
        .collect()
}

fn well_formed(xhtml: &str) -> bool {
    match parse(xhtml.trim_start_matches('\u{feff}')) {
        Ok(_) => true,
        // WebKit knows entities like &nbsp; when the page declares the XHTML DTD.
        Err(roxmltree::Error::UnknownEntityReference(..)) => xhtml.contains("//DTD XHTML"),
        // Too much to check here. As HTML it never ends in an error page, but would lose the entities.
        Err(roxmltree::Error::NodesLimitReached) => xhtml.contains("<!ENTITY"),
        Err(_) => false,
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::{io::Write, path::PathBuf};
    use zip::{ZipWriter, write::SimpleFileOptions};

    pub fn write_book(name: &str, files: &[(&str, &str)]) -> PathBuf {
        let path = std::env::temp_dir().join(format!("folha-{}-{name}.epub", std::process::id()));
        let mut zip = ZipWriter::new(File::create(&path).unwrap());
        for (name, data) in files {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(data.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        path
    }

    pub const CONTAINER: (&str, &str) = (
        "META-INF/container.xml",
        r#"<container><rootfiles><rootfile full-path="OPS/book.opf"/></rootfiles></container>"#,
    );
    pub const OPF: (&str, &str) = (
        "OPS/book.opf",
        r#"<package xmlns:dc="http://purl.org/dc/elements/1.1/"><metadata>
        <dc:title> Livro </dc:title><dc:creator>Ana</dc:creator><meta name="cover" content="c"/><dc:identifier>x1</dc:identifier></metadata><manifest>
        <item id="a" href="cap%20um.xhtml" media-type="application/xhtml+xml"/>
        <item id="b" href="../dois.xhtml" media-type="application/xhtml+xml"/>
        <item id="c" href="capa.png" media-type="image/png"/>
        <item id="gone" href="sumiu.xhtml" media-type="application/xhtml+xml"/>
        </manifest><spine><itemref idref="a"/><itemref idref="gone"/><itemref idref="b"/></spine></package>"#,
    );

    /// A book that opens, with this in its list of files and in its order.
    fn listing(items: &str, order: &str) -> String {
        format!(r#"<package><manifest><item id="a" href="a.xhtml"/>{items}</manifest><spine><itemref idref="a"/>{order}</spine></package>"#)
    }

    fn open(name: &str, opf: &str, more: &[(&str, &str)]) -> Result<Epub> {
        let path = write_book(name, &[&[CONTAINER, ("OPS/book.opf", opf), ("OPS/a.xhtml", "<p>a</p>")], more].concat());
        let book = Epub::open(&path);
        std::fs::remove_file(path).unwrap();
        book
    }

    #[test]
    fn refuses_files_that_swell() {
        let limited = |xml: &str| matches!(parse(xml), Err(roxmltree::Error::NodesLimitReached));
        let crowded = format!("<a>{}</a>", "<b/>".repeat(MAX_NODES as usize));
        assert!(limited(&crowded) && !well_formed(&crowded));
        assert!(limited(&((0..100).map(|i| format!(r#"<a xmlns:p{i}="u">"#)).collect::<String>() + &"</a>".repeat(100))));
        assert!(limited(&format!("<a {}/>", (0..2000).map(|i| format!(r#"a{i}=">" "#)).collect::<String>())));
        let entity = r#"<!DOCTYPE p [<!ENTITY a "aaa">]><p>&a;</p>"#;
        assert!(limited(entity) && well_formed(entity));

        // What honest books have: the same namespace again and again, and signs in the text.
        assert!(!limited(&format!("<p>{}</p>", r#"<m:math xmlns:m="u"/>"#.repeat(10_000))));
        let page = format!("<body><pre>{}</pre><br></body>", "=".repeat(5000));
        assert!(!limited(&page) && !well_formed(&page));
    }

    #[test]
    fn refuses_books_that_fill_the_memory() {
        let why = |book: Result<Epub>| book.err().unwrap();
        assert!(open("plain", &listing("", ""), &[]).is_ok());
        let padded = listing("", "") + &" ".repeat(MAX_TEXT as usize);
        assert_eq!(why(open("padded", &padded, &[])), "OPS/book.opf is too big");
        assert_eq!(why(open("order", &listing("", &r#"<itemref idref="a"/>"#.repeat(MAX_FILES)), &[])), "OPS/book.opf is too big");
        assert_eq!(why(open("files", &listing(&r#"<item id="b" href="b"/>"#.repeat(MAX_FILES), ""), &[])), "OPS/book.opf is too big");
        let named = open("named", &listing("", "").replace("<manifest>", &format!("<title>{}</title><manifest>", "t".repeat(5000))), &[]);
        assert_eq!(named.unwrap().title.len(), MAX_NAME);
        let long = "l".repeat(MAX_PATH);
        let far = CONTAINER.1.replace("OPS", &long);
        let path = write_book("far", &[(CONTAINER.0, &far)]);
        // The message would have the whole path.
        assert!(Epub::open(&path).is_err_and(|e| e.len() < MAX_PATH));
        std::fs::remove_file(path).unwrap();
        let book = open("long", &listing(&format!(r#"<item id="b" href="{long}"/>"#), r#"<itemref idref="b"/>"#), &[(&format!("OPS/{long}"), "b")]);
        assert_eq!(book.unwrap().spine, ["OPS/a.xhtml"]);
        // A list of what is encrypted that can't be read.
        assert!(why(open("locked", &listing("", ""), &[("META-INF/encryption.xml", &format!("<a>{}</a>", "<b/>".repeat(MAX_NODES as usize)))])).contains("DRM"));
        assert!(why(open("padlock", &listing("", ""), &[("META-INF/encryption.xml", &" ".repeat(MAX_TEXT as usize + 1))])).contains("DRM"));
    }

    #[test]
    fn keeps_titles_inside_titles_short() {
        let nav = format!("<nav>{}{}{}</nav>", r#"<a href="a.xhtml">"#.repeat(500), "word ".repeat(100_000), "</a>".repeat(500));
        let headings = headings("nav.xhtml", &nav, &["a.xhtml".into()]);
        assert_eq!(headings.len(), 500);
        assert!(headings.iter().all(|heading| (1..=MAX_NAME).contains(&heading.title.len())));
    }

    #[test]
    fn stops_reading_endless_contents() {
        let read = |xml: &str| headings("toc", xml, &["a".into()]).len();
        let link = r#"<a href="a">x</a>"#;
        assert_eq!(read(&format!("<nav>{}</nav>", link.repeat(MAX_HEADINGS + 1))), MAX_HEADINGS);
        let point = r#"<navPoint><navLabel>x</navLabel><content src="a"/></navPoint>"#;
        assert_eq!(read(&format!("<ncx>{}</ncx>", point.repeat(MAX_HEADINGS + 1))), MAX_HEADINGS);
        // A title is looked for near its link.
        assert_eq!(read(&format!(r#"<nav>{link}<a href="a">{}x</a></nav>"#, "<i/>".repeat(1000))), 1);
    }

    #[test]
    fn reads_a_repeated_chapter_once() {
        let mut book = open("again", &listing("", r#"<itemref idref="a"/>"#), &[]).unwrap();
        assert_eq!((book.spine.len(), book.words(0)), (2, 1));
        assert!(Arc::ptr_eq(&book.survey(0), &book.survey(1)));
    }

    #[test]
    fn reads_metadata_and_spine() {
        let path = write_book(
            "ok",
            &[CONTAINER, OPF, ("OPS/cap um.xhtml", "<p>um</p>"), ("dois.xhtml", "<p>dois<br></p>"), ("OPS/capa.png", "png")],
        );
        let mut book = Epub::open(&path).unwrap();
        assert_eq!(book.title, "Livro");
        assert_eq!(book.key, "x1|Livro");
        assert_eq!(book.author, "Ana");
        assert_eq!(book.cover().unwrap(), b"png");
        assert_eq!(book.spine, ["OPS/cap um.xhtml", "dois.xhtml"]);
        assert_eq!(book.progress(0, 0.0), 0.0);
        assert_eq!(book.progress(1, 1.0), 1.0);
        assert_eq!(book.resource("OPS/cap um.xhtml").unwrap().1, "application/xhtml+xml");
        assert_eq!(book.resource("dois.xhtml").unwrap().1, "text/html");
        assert!(book.resource("nada").is_err());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn reads_both_kinds_of_contents() {
        let spine = ["OPS/um.xhtml".to_owned(), "OPS/dois 2.xhtml".to_owned()];
        let seen = |xml: &str| -> Vec<_> {
            let list = headings("OPS/nav/toc.x", xml, &spine);
            list.into_iter().map(|h| (h.title, h.depth, h.chapter, h.id)).collect()
        };
        let expected = [
            ("Um".to_owned(), 0, 0, String::new()),
            ("Parte B".to_owned(), 1, 1, "é".to_owned()),
        ];
        let nav = r#"<html xmlns:epub="e"><nav epub:type="landmarks"><ol><li><a href="../um.xhtml">Não</a></li></ol></nav>
            <nav epub:type="toc"><ol><li><a href="../um.xhtml">Um</a><ol><li><a href="../dois%202.xhtml#%C3%A9">Parte
            <i>B</i></a></li><li><a href="fora.xhtml">Fora</a></li></ol></li></ol></nav></html>"#;
        assert_eq!(seen(nav), expected);
        let ncx = r#"<ncx><navMap><navPoint><navLabel><text>Um</text></navLabel><content src="../um.xhtml"/>
            <navPoint><navLabel><text>Parte B</text></navLabel><content src="../dois%202.xhtml#%C3%A9"/></navPoint>
            </navPoint></navMap></ncx>"#;
        assert_eq!(seen(ncx), expected);
        assert!(seen("<nav>").is_empty());
    }

    #[test]
    fn refuses_drm_and_garbage() {
        let encryption = (
            "META-INF/encryption.xml",
            r#"<encryption><CipherReference URI="OPS/cap%20um.xhtml"/></encryption>"#,
        );
        let path = write_book("drm", &[CONTAINER, OPF, ("OPS/cap um.xhtml", "x"), encryption]);
        assert!(Epub::open(&path).err().unwrap().contains("DRM"));
        std::fs::write(&path, "isto não é um zip").unwrap();
        assert!(Epub::open(&path).is_err());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn groups_files_into_chapters() {
        let heading = |title: &str, depth, chapter| Heading { title: title.into(), depth, chapter, id: String::new() };
        let list = |headings: &[Heading], files| -> Vec<_> {
            parts("Livro", headings, files).into_iter().map(|p| (p.name, p.files)).collect()
        };
        let plain = [heading("Um", 0, 1), heading("1.1", 1, 2), heading("Dois", 0, 3), heading("Fim", 0, 3)];
        assert_eq!(list(&plain, 5), [("Livro".into(), 0..=0), ("Um".into(), 1..=2), ("Dois".into(), 3..=4)]);
        let grouped = [heading("Part I", 0, 0), heading("Um", 1, 1), heading("1.1", 2, 2), heading("Dois", 1, 3)];
        assert_eq!(list(&grouped, 4), [("Part I".into(), 0..=0), ("Um".into(), 1..=2), ("Dois".into(), 3..=3)]);
        assert_eq!(list(&[heading("Seção", 0, 0)], 1), [("Livro".into(), 0..=0)]);
        let titled = [heading("Capa", 0, 0), heading("Livro", 0, 1), heading("Um", 1, 2), heading("Dois", 1, 3), heading("Três", 1, 4)];
        assert_eq!(list(&titled, 5).len(), 5);
        assert_eq!([&plain[..], &grouped, &titled].map(|headings| chapter_depth("Livro", headings)), [0, 1, 1]);
        // A single chapter with many sections is still one chapter.
        assert_eq!(chapter_depth("Outro", &titled), 0);
        assert_eq!(count_words("<head><title>a b</title></head><body class='x y'><p>um <b>dois</b></p>três</body>"), 3);
    }
}
