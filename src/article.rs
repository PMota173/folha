use std::{
    cell::RefCell,
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    rc::Rc,
    time::{Duration, Instant},
};

use gtk4::{gio, glib};
use serde_json::Value;
use webkit6::{NetworkSession, WebView, prelude::*};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use crate::{lang::tr, epub::Epub, library, reader};

pub const SHELF: &str = "Articles";
/// Some pages never stop loading; by then the text is there.
const PATIENCE: Duration = Duration::from_secs(20);
const MAX_IMAGES: usize = 200;
const MAX_IMAGE: &str = "20M";

type Result<T> = std::result::Result<T, String>;

/// The address in what was typed or copied, if it looks like one.
pub fn address(text: &str) -> Option<String> {
    let text = text.trim();
    let url = if text.contains("://") { text.to_owned() } else { format!("https://{text}") };
    let parsed = glib::Uri::parse(&url, glib::UriFlags::NONE).ok()?;
    let host = parsed.host()?;
    let web = matches!(parsed.scheme().as_str(), "http" | "https");
    (web && host.contains('.') && !text.contains(char::is_whitespace)).then_some(url)
}

/// Saves the article at `url` as a book in its own shelf. Says where, and how many images are missing.
pub async fn save(url: &str) -> Result<(PathBuf, usize)> {
    let article = extract(url).await?;
    gio::spawn_blocking(move || {
        let folder = glib::mkdtemp(std::env::temp_dir().join("folha-XXXXXX")).ok_or(tr("I couldn't create a temporary folder"))?;
        let images = download(&article, &folder);
        fs::remove_dir_all(&folder).ok();
        let shelf = shelf(&library::folder());
        let missing = images.iter().filter(|image| image.is_none()).count();
        Ok((write(&article, &images, &shelf)?, missing))
    })
    .await
    .map_err(|_| tr("something went wrong while putting the article together").to_owned())?
}

async fn extract(url: &str) -> Result<Value> {
    reader::prepare();
    let session = NetworkSession::new_ephemeral();
    // The page runs its scripts here, and would leave files in the downloads folder.
    session.connect_download_started(|_, download| download.cancel());
    let view = WebView::builder().network_session(&session).is_muted(true).build();
    let failure = Rc::new(RefCell::new(None));
    let failed = failure.clone();
    view.connect_load_failed(move |_, _, _, error| {
        failed.replace(Some(t!("I couldn't open the page: {}", error.message())));
        true
    });
    view.load_uri(url);
    let start = Instant::now();
    while view.is_loading() && start.elapsed() < PATIENCE {
        glib::timeout_future(Duration::from_millis(100)).await;
    }
    if let Some(error) = failure.take() {
        return Err(error);
    }

    let response = view.main_resource().and_then(|page| page.response()).ok_or(tr("the page didn't answer"))?;
    if response.status_code() >= 400 {
        return Err(t!("the site answered with error {}", response.status_code()));
    }
    let mime = response.mime_type().unwrap_or_default();
    if !mime.contains("html") {
        return Err(t!("the link is not an article, it is a {} file", mime));
    }
    // Some pages only write their text once loaded.
    glib::timeout_future(Duration::from_millis(500)).await;
    let script = concat!(include_str!("../vendor/Readability.js"), include_str!("article.js")).replace("interactive content", tr("interactive content"));
    let article = view
        .evaluate_javascript_future(&script, Some("folha"), None)
        .await
        .map_err(|e| t!("I couldn't read the page: {}", e.message()))?;
    serde_json::from_str(&article.to_str())
        .ok()
        .filter(Value::is_object)
        .ok_or(tr("I couldn't find an article on this page").into())
}

/// Each image and its type, in order; `None` for the ones that couldn't be downloaded.
fn download(article: &Value, folder: &Path) -> Vec<Option<(Vec<u8>, String)>> {
    let urls: Vec<_> = article["images"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    if urls.is_empty() {
        return vec![];
    }
    let mut curl = Command::new("curl");
    curl.args(["-q", "--silent", "--location", "--globoff", "--compressed", "--parallel", "--parallel-max", "8"]);
    curl.args(["--proto", "=http,https", "--max-time", "60", "--max-filesize", MAX_IMAGE, "--user-agent", "Mozilla/5.0"]);
    curl.arg("--referer").arg(article["url"].as_str().unwrap_or_default());
    for (i, url) in urls.iter().take(MAX_IMAGES).enumerate() {
        curl.arg("--output").arg(folder.join(i.to_string())).arg("--url").arg(url);
    }
    if let Err(e) = curl.status() {
        eprintln!("folha: couldn't run curl: {e}");
    }
    let image = |i: usize| {
        let data = fs::read(folder.join(i.to_string())).ok()?;
        // An error page is also a file. The content tells them apart.
        let (kind, _) = gio::content_type_guess(None::<&Path>, data.as_slice());
        let mime = gio::content_type_get_mime_type(&kind)?;
        mime.starts_with("image/").then(|| (data, mime.into()))
    };
    (0..urls.len()).map(image).collect()
}

/// Whether a folder's name is the articles', however the reader writes it.
pub fn is_shelf(name: &str) -> bool {
    name.eq_ignore_ascii_case(SHELF)
}

/// The folder of the articles: the one that is there or, without any, a new one.
fn shelf(books: &Path) -> PathBuf {
    let folders = fs::read_dir(books).into_iter().flatten().filter_map(|entry| Some(entry.ok()?.path()));
    let mut there = folders.filter(|path| path.is_dir() && path.file_name().and_then(|name| name.to_str()).is_some_and(is_shelf));
    there.next().unwrap_or_else(|| books.join(SHELF))
}

/// A free file name for the book, or the one it already has.
pub fn place(shelf: &Path, title: &str, key: &str) -> PathBuf {
    let clean: String = title.chars().map(|c| if c.is_control() || "/\\:*?\"<>|".contains(c) { ' ' } else { c }).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean: String = clean.trim_start_matches('.').chars().take(80).collect();
    let name = if clean.is_empty() { tr("article") } else { clean.trim_end() };
    let names = std::iter::once(format!("{name}.epub")).chain((2..).map(|n| format!("{name} ({n}).epub")));
    let mut paths = names.map(|name| shelf.join(name));
    paths.find(|path| !path.exists() || Epub::open(path).is_ok_and(|book| book.key == key)).expect("endless")
}

fn write(article: &Value, images: &[Option<(Vec<u8>, String)>], shelf: &Path) -> Result<PathBuf> {
    let field = |name: &str| article[name].as_str().unwrap_or_default();
    let escaped = |name: &str| glib::markup_escape_text(field(name));
    // Spaces are trimmed when the book is opened, and the key must match.
    let path = place(shelf, field("title"), &format!("{}|{}", field("url"), field("title").trim()));

    let mut items = String::new();
    for (i, image) in images.iter().enumerate() {
        if let Some((_, mime)) = image {
            items += &format!("<item id=\"i{i}\" href=\"images/{i}\" media-type=\"{mime}\"/>");
        }
    }
    let mut contents = String::new();
    for heading in article["headings"].as_array().into_iter().flatten() {
        let part = |i: usize| glib::markup_escape_text(heading[i].as_str().unwrap_or_default());
        contents += &format!("<li><a href=\"article.xhtml#{}\">{}</a></li>", part(1), part(0));
    }
    if contents.is_empty() {
        contents = format!("<li><a href=\"article.xhtml\">{}</a></li>", escaped("title"));
    }
    let opf = format!(
        "<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"id\">\
         <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:identifier id=\"id\">{}</dc:identifier>\
         <dc:title>{}</dc:title><dc:creator>{}</dc:creator><dc:language>{}</dc:language></metadata>\
         <manifest><item id=\"article\" href=\"article.xhtml\" media-type=\"application/xhtml+xml\"/>\
         <item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>{items}</manifest>\
         <spine><itemref idref=\"article\"/></spine></package>",
        escaped("url"), escaped("title"), escaped("author"), escaped("language"),
    );
    let nav = format!(
        "<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\">\
         <head><title/></head><body><nav epub:type=\"toc\"><ol>{contents}</ol></nav></body></html>"
    );
    let container = "<container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\"><rootfiles>\
         <rootfile full-path=\"book.opf\" media-type=\"application/oebps-package+xml\"/></rootfiles></container>";

    let save = || -> std::io::Result<PathBuf> {
        fs::create_dir_all(shelf)?;
        // Hidden from the library until it is whole.
        let temp = shelf.join(format!(".{}.tmp", std::process::id()));
        let mut zip = ZipWriter::new(File::create(&temp)?);
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file("mimetype", stored)?;
        zip.write_all(b"application/epub+zip")?;
        for (name, text) in [
            ("META-INF/container.xml", container),
            ("book.opf", &opf),
            ("nav.xhtml", &nav),
            ("article.xhtml", field("xhtml")),
        ] {
            zip.start_file(name, deflated)?;
            zip.write_all(text.as_bytes())?;
        }
        for (i, image) in images.iter().enumerate() {
            if let Some((data, _)) = image {
                zip.start_file(format!("images/{i}"), stored)?;
                zip.write_all(data)?;
            }
        }
        zip.finish()?.sync_all()?;
        fs::rename(temp, &path)?;
        Ok(path)
    };
    save().map_err(|e| t!("I couldn't save the article: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keeps_the_folder_as_the_reader_wrote_it() {
        let books = std::env::temp_dir().join(format!("folha-shelf-{}", std::process::id()));
        fs::create_dir_all(&books).unwrap();
        assert_eq!(shelf(&books), books.join("Articles"));
        fs::create_dir(books.join("articles")).unwrap();
        assert_eq!(shelf(&books), books.join("articles"));
        fs::remove_dir_all(books).unwrap();
    }

    #[test]
    fn tells_addresses_from_other_text() {
        assert_eq!(address(" jalammar.github.io/x ").as_deref(), Some("https://jalammar.github.io/x"));
        assert_eq!(address("http://a.com/b?c=1#d").as_deref(), Some("http://a.com/b?c=1#d"));
        for other in ["", "uma frase. com ponto", "file:///etc/passwd", "javascript:alert(1)", "palavra"] {
            assert_eq!(address(other), None, "{other}");
        }
    }

    #[test]
    fn writes_books_that_open_and_never_replaces_another() {
        let shelf = std::env::temp_dir().join(format!("folha-article-{}", std::process::id()));
        let article = |url: &str| {
            json!({
                "title": "../R&D: <um> guia", "author": "Ana & Bia", "url": url, "language": "pt",
                "xhtml": "<html xmlns=\"http://www.w3.org/1999/xhtml\"><body><h2 id=\"a\">Olá</h2></body></html>",
                "headings": [["Olá <b>", "a"]], "images": [],
            })
        };
        let images = [Some((vec![1, 2, 3], "image/png".to_owned())), None];
        let first = write(&article("https://a.com/?x=1&y=2"), &images, &shelf).unwrap();
        assert_eq!(first.parent(), Some(shelf.as_path()));
        let mut book = Epub::open(&first).unwrap();
        assert_eq!((book.title.as_str(), book.author.as_str()), ("../R&D: <um> guia", "Ana & Bia"));
        assert_eq!(book.key, "https://a.com/?x=1&y=2|../R&D: <um> guia");
        assert_eq!(book.contents()[0].title, "Olá <b>");
        assert_eq!(book.resource("images/0").unwrap(), (vec![1, 2, 3], "image/png".into()));
        assert_eq!(write(&article("https://a.com/?x=1&y=2"), &images, &shelf).unwrap(), first);
        assert_ne!(write(&article("https://b.com"), &images, &shelf).unwrap(), first);
        fs::remove_dir_all(shelf).unwrap();
    }
}
