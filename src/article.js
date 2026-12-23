// Runs after Readability.js, in its own world. Gives back the article as an EPUB chapter.
(() => {
  const copy = document.cloneNode(true);
  // This page is never on screen, so the browser settles for the smallest version of each image.
  const sharpest = (srcset) => {
    const versions = [...(srcset ?? "").matchAll(/(\S*[^,\s])\s+([\d.]+)([wx])/g)]
      .map(([, url, size, unit]) => [url, unit === "x" ? size * 800 : Number(size)])
      .sort(([, a], [, b]) => a - b);
    return (versions.findLast(([, size]) => size <= 2400) ?? versions[0])?.[0];
  };
  // The copy doesn't know which of its sources each image ended up with.
  const live = document.querySelectorAll("img");
  copy.querySelectorAll("img").forEach((image, i) => {
    const source = sharpest(image.getAttribute("srcset")) ?? live[i]?.currentSrc;
    if (source) image.src = source;
    image.removeAttribute("srcset");
    // The height wouldn't follow when the width shrinks to the page.
    if (image.hasAttribute("width")) image.removeAttribute("height");
  });
  // Icons say nothing on paper.
  const drawings = [...document.querySelectorAll("svg")].map((svg) => svg.getBoundingClientRect().width);
  copy.querySelectorAll("svg").forEach((svg, i) => {
    if (drawings[i] <= 48) svg.remove();
  });
  // Readability judges by names, and drops figures wrapped in something called "media".
  for (const figure of copy.querySelectorAll("figure, img")) {
    const text = figure.textContent.trim();
    for (let box = figure; box && box !== copy.body && box.textContent.trim() === text; box = box.parentElement) {
      box.removeAttribute("class");
      box.removeAttribute("id");
    }
  }
  // Formulas are drawn twice, for the eyes and for screen readers. The second one needs no styles.
  for (const formula of copy.querySelectorAll(".katex, mjx-container")) {
    const math = formula.querySelector("math");
    if (math) formula.replaceWith(math);
  }
  for (const frame of copy.querySelectorAll("iframe[src]")) {
    const link = copy.createElement("a");
    link.href = frame.src;
    link.textContent = `[${frame.title || "interactive content"}]`;
    frame.replaceWith(link);
  }
  const found = new Readability(copy).parse();
  if (!found || found.textContent.trim().length < 400) return "null";

  const page = document.implementation.createDocument("http://www.w3.org/1999/xhtml", "html");
  const make = (name, text, parent) => {
    const element = page.createElementNS("http://www.w3.org/1999/xhtml", name);
    if (text) element.textContent = text;
    return parent.appendChild(element);
  };
  const title = found.title.trim() || location.hostname;
  make("title", title, make("head", "", page.documentElement));
  const body = make("body", "", page.documentElement);
  make("h1", title, body);
  const about = make("p", "", body);
  const source = make("a", location.hostname, about);
  source.setAttribute("href", location.href);
  const date = new Date(found.publishedTime ?? NaN);
  const author = (found.byline ?? "").replace(/\s+/g, " ").trim().slice(0, 100);
  const facts = [author, isNaN(date) ? "" : date.toLocaleDateString("pt-BR")].filter(Boolean).join(" · ");
  if (facts) about.prepend(`${facts} · `);

  const parsed = new DOMParser().parseFromString(found.content, "text/html");
  const images = [];
  for (const image of parsed.querySelectorAll("img")) {
    const url = new URL(image.getAttribute("src") ?? "", document.baseURI).href;
    if (/^data:image\//.test(url)) continue;
    if (!/^https?:/.test(url)) {
      image.remove();
      continue;
    }
    let index = images.indexOf(url);
    if (index < 0) index = images.push(url) - 1;
    image.setAttribute("src", `images/${index}`);
  }
  const headings = [];
  for (const heading of parsed.querySelectorAll("h1, h2, h3")) {
    const text = heading.textContent.replace(/\s+/g, " ").trim();
    if (!text) continue;
    heading.id ||= `folha-${headings.length}`;
    headings.push([text, heading.id]);
  }
  // HTML takes attributes and characters that XML doesn't.
  for (const element of parsed.body.querySelectorAll("*")) {
    for (const { name, namespaceURI } of [...element.attributes]) {
      const plain = /^[a-z_][\w.-]*$/i.test(name) && !/^(on|srcset|sizes|loading|xmlns)/i.test(name);
      if (!plain && !namespaceURI) element.removeAttribute(name);
    }
  }
  body.append(...[...parsed.body.childNodes].map((node) => page.importNode(node, true)));
  const xhtml = new XMLSerializer().serializeToString(page).replace(/[\0-\x08\x0B\x0C\x0E-\x1F\uFFFE\uFFFF]/g, "");
  return JSON.stringify({
    title, xhtml, images, headings,
    author: author || (found.siteName ?? "").trim() || location.hostname,
    url: location.href.replace(/#.*/, ""),
    language: /^[\w-]+$/.test(found.lang ?? "") ? found.lang : "und",
  });
})();
