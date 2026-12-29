// Runs in its own world: the book's scripts are off and can't reach this.
// The position is an offset into the chapter's text, so it survives any change of layout.
(() => {
  const send = (message) =>
    webkit.messageHandlers.folha.postMessage(JSON.stringify({ from: location.href, path: location.pathname, ...message }));
  const range = document.createRange();
  let page = 0, pages = 1, offset = 0, fresh = true;

  const left = () => document.body.getBoundingClientRect().left;
  // innerWidth is rounded, and with scaled text the error would add up page after page.
  const width = () => document.body.getBoundingClientRect().width;
  // In Hebrew and Arabic the pages follow each other to the left.
  let leftward = false;
  const column = (x, origin) => Math.max(0, Math.floor((x - origin) / width()) * (leftward ? -1 : 1));

  // Never shown, and scripts are already gone from the page but not from a parsed chapter.
  const visible = (node) =>
    /^(script|style|noscript)$/i.test(node.localName ?? "") ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT;

  // Text nodes and images, each with the offset where it starts.
  function* units(root = document.body) {
    const walker = root.ownerDocument.createTreeWalker(
      root, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT, visible);
    let start = 0;
    while (walker.nextNode()) {
      const node = walker.currentNode;
      const text = node.nodeType === Node.TEXT_NODE;
      if (!text && !/^(img|svg)$/i.test(node.localName)) continue;
      const length = text ? node.length : 1;
      yield { node, text, start, length };
      start += length;
    }
  }

  function rects(unit, from = 0, to = unit.length) {
    if (!unit.text) return unit.node.getClientRects();
    range.setStart(unit.node, from);
    range.setEnd(unit.node, to);
    return range.getClientRects();
  }

  // Finding a page's start walks the whole chapter, and turning asks for the same ones again.
  const starts = new Map();
  function offsetOf(target) {
    if (!starts.has(target)) starts.set(target, findOffset(target));
    return starts.get(target);
  }

  function findOffset(target) {
    const origin = left();
    let end = 0;
    for (const unit of units()) {
      end = unit.start + unit.length;
      const boxes = rects(unit);
      if (!boxes.length || column(boxes[boxes.length - 1].left, origin) < target) continue;
      if (column(boxes[0].left, origin) >= target) return unit.start;
      let low = 0, high = unit.length;
      while (low < high) {
        const middle = (low + high) >> 1;
        const boxes = rects(unit, 0, middle + 1);
        if (boxes.length && column(boxes[boxes.length - 1].left, origin) >= target) high = middle;
        else low = middle + 1;
      }
      return unit.start + low;
    }
    return end;
  }

  function pageOf(target) {
    const origin = left();
    for (const unit of units()) {
      if (unit.start + unit.length <= target) continue;
      const boxes = rects(unit, Math.max(0, target - unit.start));
      if (boxes.length) return column(boxes[0].left, origin);
    }
    return pages - 1;
  }

  function measure() {
    starts.clear();
    // WebKit reuses page breaks from the previous layout, and they come out wrong. Start from nothing.
    document.body.style.setProperty("display", "none", "important");
    document.body.getBoundingClientRect();
    document.body.style.removeProperty("display");
    leftward = getComputedStyle(document.body).direction === "rtl";
    // Only what can be seen counts: an empty box at the end would add a blank page.
    const origin = left();
    let last = 0;
    for (const unit of units()) for (const box of rects(unit)) last = Math.max(last, column(box.left, origin));
    pages = last + 1;
  }

  function show(target) {
    page = Math.min(Math.max(target, 0), pages - 1);
    document.body.style.setProperty("transform", `translateX(${page * width() * (leftward ? 1 : -1)}px)`, "important");
    const start = offsetOf(page);
    // Past the end on the last page, so that it holds even an empty chapter's only offset.
    const end = page + 1 < pages ? offsetOf(page + 1) : Number.MAX_SAFE_INTEGER;
    send({ page, pages, offset, start, end, text: excerpt(start, 120), ahead: excerpt(start, 2500), fresh, amount: amount(start, end), left: left_from(start) });
    fresh = false;
    tell();
  }

  // What there is to read between two offsets: words of text and of code, and figures.
  function amount(from, end) {
    let text = "", code = "", figures = 0, to = from, last;
    for (const unit of units()) {
      if (unit.start + unit.length <= from) continue;
      if (unit.start >= end) break;
      to = Math.min(unit.start + unit.length, end);
      if (!unit.text) {
        figures++;
        continue;
      }
      const block = unit.node.parentElement.closest("p, li, h1, h2, h3, h4, h5, h6, td, th, dt, dd, pre, div, body");
      const part = (block === last ? "" : " ") + unit.node.data.slice(Math.max(0, from - unit.start), end - unit.start);
      last = block;
      if (block.closest("pre")) code += part;
      else text += part;
    }
    const words = (text) => text.match(/\S*[\p{L}\p{N}]\S*/gu)?.length ?? 0;
    return { to, words: words(text), code: words(code), figures };
  }

  // What there is to read from an offset to the end of the chapter. The text never changes, so it is counted once.
  let counts;
  function left_from(from) {
    counts ??= Array.from(units(), ({ node, text, start, length }) => {
      const words = text ? node.data.match(/\S*[\p{L}\p{N}]\S*/gu)?.length ?? 0 : 0;
      const code = words && node.parentElement.closest("pre") ? words : 0;
      return { start, length, words: words - code, code, figures: text ? 0 : 1 };
    });
    const left = { words: 0, code: 0, figures: 0 };
    for (const unit of counts) {
      const part = Math.min(1, (unit.start + unit.length - from) / unit.length);
      if (part > 0) for (const kind in left) left[kind] += unit[kind] * part;
    }
    return left;
  }

  // An image counts as one character, so positions in here are offsets.
  function textOf(root) {
    let text = "";
    for (const unit of units(root)) text += unit.text ? unit.node.data : "\uFFFC";
    return text;
  }

  const tidy = (text) => text.replace(/[\s\uFFFC]+/g, " ");

  function excerpt(from, limit) {
    let text = "";
    for (const unit of units()) {
      if (!unit.text || unit.start + unit.length <= from) continue;
      text += unit.node.data.slice(Math.max(0, from - unit.start));
      if (tidy(text).length > limit) break;
    }
    return tidy(text).trim().slice(0, limit);
  }

  function rangeAt(from, length) {
    const found = new Range();
    for (const unit of units()) {
      const end = unit.start + unit.length;
      if (!unit.text || end <= from) continue;
      if (unit.start <= from) found.setStart(unit.node, from - unit.start);
      if (end >= from + length) {
        found.setEnd(unit.node, Math.max(0, from + length - unit.start));
        return found;
      }
    }
  }

  function select(from, length) {
    const selection = getSelection();
    selection.removeAllRanges();
    const found = length && rangeAt(from, length);
    if (found) selection.addRange(found);
  }

  // What the keyboard can select, as [offset, length, is code]: sentences of text and lines of code.
  let parts;
  function split() {
    if (parts) return;
    parts = [];
    const sentences = new Intl.Segmenter(undefined, { granularity: "sentence" });
    let block, code, start, text = "";
    const flush = () => {
      // A line break in the file isn't the end of a sentence.
      const pieces = code ? text.match(/.*\n?/g) : Array.from(sentences.segment(text.replace(/\s/g, " ")), (s) => s.segment);
      let at = start;
      for (const piece of pieces) {
        const skipped = code ? 0 : piece.length - piece.trimStart().length;
        const length = piece.trimEnd().length - skipped;
        if (length > 0) parts.push([at + skipped, length, code]);
        at += piece.length;
      }
      text = "";
    };
    for (const unit of units()) {
      const shown = unit.text && (rects(unit).length || !unit.node.data.trim());
      let owner = shown ? unit.node.parentElement : null;
      while (owner && /^(inline|contents|ruby)/.test(getComputedStyle(owner).display)) owner = owner.parentElement;
      if (owner !== block) {
        flush();
        block = owner;
        start = unit.start;
        code = owner && /^(pre|pre-wrap|break-spaces)$/.test(getComputedStyle(owner).whiteSpace);
      }
      if (owner) text += unit.node.data;
    }
    flush();
  }

  // The parts the selection goes from and to, or the exact text chosen with the mouse.
  let anchor = 0, head = 0, exact = null, picking = false, pointed = false;
  // Where the text chosen with the mouse is on the screen, for what can be done with it to stay beside it.
  function tell() {
    if (!picking || !pointed || getSelection().isCollapsed) return;
    const boxes = Array.from(getSelection().getRangeAt(0).getClientRects()).filter((box) => box.width && box.left < innerWidth && box.right > 0);
    if (boxes.length) send({ at: [Math.min(...boxes.map((box) => box.left)), Math.min(...boxes.map((box) => box.top)), Math.max(...boxes.map((box) => box.bottom))] });
  }
  function drop() {
    if (picking) send({ picked: false });
    picking = false;
  }
  function chosen() {
    if (exact) return exact;
    const [first, last] = [parts[Math.min(anchor, head)], parts[Math.max(anchor, head)]];
    return [first[0], last[0] + last[1] - first[0]];
  }

  function adopt(selected) {
    let from, to;
    for (const { node, text, start, length } of units()) {
      if (!text || !selected.intersectsNode(node)) continue;
      from ??= start + (node === selected.startContainer ? selected.startOffset : 0);
      to = start + (node === selected.endContainer ? selected.endOffset : length);
    }
    return to > from ? [from, to - from] : null;
  }

  // Goes where a query like "?at=120&len=5" or "?id=intro" says.
  function go(target) {
    const query = new URLSearchParams(target);
    const at = query.get("at");
    select(Number(at), Number(query.get("len")));
    if (at === "end") open(pages - 1);
    else if (query.has("id")) openId(query.get("id"));
    else if (query.has("part")) open(Math.min(pages - 1, Math.floor(Number(query.get("part")) * pages)));
    else {
      offset = Number(at) || 0;
      show(pageOf(offset));
    }
  }

  function open(target) {
    offset = offsetOf(target);
    show(target);
  }

  function openId(id) {
    const element = document.getElementById(id);
    open(element ? column(element.getBoundingClientRect().left, left()) : 0);
  }

  const hrefOf = (link) => link.getAttribute("href") ?? link.getAttribute("xlink:href");
  // Without the query that brought us here, which a link to the same chapter would inherit.
  const addressOf = (href) => new URL(href, document.baseURI.split("?")[0]).href;
  const blocks = "p, li, dd, td, aside, blockquote, h1, h2, h3, h4, h5, h6, div, section, body";

  // Whether a link is the mark of a note. One that opens its own paragraph is a note's way back to the text.
  function marksNote(link) {
    const label = link.textContent.trim();
    const said = [link.getAttribute("epub:type"), link.dataset.type, link.getAttribute("role")].some((kind) => /noteref/.test(kind ?? ""));
    if (!label || !(said || /^[[(]?(\d{1,4}|[*†‡§]{1,3})[\])]?$/.test(label))) return false;
    return said || !link.closest(blocks).textContent.trim().startsWith(label);
  }

  // The text a link leads to. A note may have its id on an empty mark inside the paragraph.
  function textAt(root, id, limit) {
    const element = id ? root.getElementById(id) : root.body;
    if (!element) return "";
    const block = /^(a|span|sup|small|b|i|em|strong)$/i.test(element.localName) ? element.closest(blocks) : element;
    const text = tidy(textOf(block)).trim();
    return text.length > limit ? text.slice(0, limit).trimEnd() + "…" : text;
  }

  // The book's own style rules, also the ones inside others.
  function* rulesIn(rules) {
    for (const rule of rules) {
      if (rule.selectorText) yield rule;
      else try { yield* rulesIn((rule.styleSheet ?? rule).cssRules ?? []); } catch { /* Not a sheet of ours to read. */ }
    }
  }
  function* bookRules() {
    for (const sheet of document.styleSheets) try { yield* rulesIn(sheet.cssRules); } catch { /* The same. */ }
  }

  // Some selectors, like the ones with a namespace, only work in a sheet.
  function matching(selector) {
    try { return [...document.body.querySelectorAll(selector)]; } catch { return []; }
  }

  // Text in fixed sizes would ignore the reader's: they become parts of it, as if the book had been made for the usual 16px.
  const inRem = { px: 1 / 16, pt: 1 / 12, pc: 1, in: 6, cm: 6 / 2.54, mm: 6 / 25.4, q: 6 / 101.6 };
  const named = { "xx-small": 9, "x-small": 10, small: 13, medium: 16, large: 18, "x-large": 24, "xx-large": 32, "xxx-large": 48 };
  function freeSize(style) {
    const size = style.fontSize.toLowerCase(), [, number, unit] = size.match(/^([\d.]+)([a-z]+)$/) ?? [];
    const rem = named[size] / 16 || number * inRem[unit];
    if (rem) style.setProperty("font-size", `${rem}rem`, style.getPropertyPriority("font-size"));
  }
  function freeSizes() {
    // In a page of fixed size, the text has to fit its place. And in a drawing, the drawing.
    if (/width\s*=\s*\d/i.test(document.querySelector("meta[name=viewport]")?.content ?? "")) return;
    const drawings = document.body.querySelector("svg");
    for (const rule of bookRules()) {
      if (rule.style?.fontSize && !(drawings && matching(rule.selectorText).some((element) => element.closest("svg")))) freeSize(rule.style);
    }
    for (const element of document.body.querySelectorAll("[style*=font i]")) if (!element.closest("svg")) freeSize(element.style);
    for (const element of document.body.querySelectorAll("font[size]")) {
      const size = element.getAttribute("size").trim(), step = Number(size) + (/^[+-]/.test(size) ? 3 : 0);
      if (step && !element.style.fontSize) element.style.fontSize = `${Object.values(named)[Math.min(7, Math.max(1, step))] / 16}rem`;
    }
  }

  // Books often mark code only with a font. Its name tells, since the font itself may be missing.
  function markCode() {
    const mono = /mono(?!type)|courier|consol|menlo|typewriter|^["']?ltype|inconsolata|(source|fira) ?code/i;
    const all = document.body.textContent.length;
    for (const rule of bookRules()) {
      if (!mono.test(rule.style?.fontFamily)) continue;
      const found = matching(rule.selectorText).filter((element) => !element.closest("pre, code, kbd, samp, tt"));
      // A book all in such a font is only typewritten.
      if (found.reduce((sum, element) => sum + element.textContent.length, 0) < all / 2) for (const element of found) element.dataset.code = "";
    }
  }

  // A drawing is dark on a light ground. A cover, alone on its page, is a picture even if it is light.
  function isDrawing(image) {
    if (image.localName !== "img") return !image.querySelector("image");
    if (!document.querySelector("p, li, h1, h2, h3, table")) return false;
    const side = 24, canvas = document.createElementNS("http://www.w3.org/1999/xhtml", "canvas");
    canvas.width = canvas.height = side;
    const pen = canvas.getContext("2d");
    pen.fillStyle = "#fff";
    pen.fillRect(0, 0, side, side);
    try {
      pen.drawImage(image, 0, 0, side, side);
      const dots = pen.getImageData(0, 0, side, side).data;
      let light = 0;
      for (let i = 0; i < dots.length; i += 4) light += dots[i] + dots[i + 1] + dots[i + 2];
      return light / (765 * side * side) > 0.75;
    } catch {
      return false;
    }
  }

  // Pictures in the page's two colors: in a drawing black is the ink, and in a photo the darker of the two.
  const kinds = new Map();
  function ink() {
    document.getElementById("folha-ink")?.remove();
    const style = getComputedStyle(document.documentElement);
    const inked = style.getPropertyValue("--figures").trim() === "ink";
    const images = document.body.querySelectorAll("img, svg:not(svg svg)");
    if (inked && images.length) {
      const parts = (color) => color.match(/[\d.]+/g).slice(0, 3).map((part) => part / 255);
      const colors = [parts(style.color), parts(style.backgroundColor)];
      const sum = (color) => color[0] + color[1] + color[2];
      const tones = [...colors].sort((a, b) => sum(a) - sum(b));
      // Pale colors would fade on the page: a drawing gets more ink than it had.
      const curve = (gain) => [0, 1, 2, 3, 4, 5, 6, 7, 8].map((step) => 1 - Math.min(1, gain * (1 - step / 8)));
      const table = (from, to, gain) => curve(gain).map((at) => (from + (to - from) * at).toFixed(3)).join(" ");
      const filter = (id, [from, to], gain) =>
        `<filter id="${id}" color-interpolation-filters="sRGB"><feColorMatrix type="saturate" values="0"/><feComponentTransfer>` +
        ["R", "G", "B"].map((part, i) => `<feFunc${part} type="table" tableValues="${table(from[i], to[i], gain)}"/>`).join("") +
        "</feComponentTransfer></filter>";
      const svg = `<svg xmlns="http://www.w3.org/2000/svg" id="folha-ink" style="position:absolute!important;width:0!important;height:0!important">` +
        filter("folha-drawing", colors, 1.7) + filter("folha-photo", tones, 1) + "</svg>";
      document.documentElement.append(document.importNode(new DOMParser().parseFromString(svg, "image/svg+xml").documentElement, true));
    }
    for (const image of images) {
      if (inked && !kinds.has(image)) kinds.set(image, isDrawing(image) ? "drawing" : "photo");
      if (inked) image.style.setProperty("filter", `url(#folha-${kinds.get(image)})`);
      else image.style.removeProperty("filter");
    }
  }

  // WebKit gives the text of a highlight its usual color even when selected, which hides it: there the selection goes alone.
  let painted = [];
  function paint() {
    const selection = getSelection();
    const selected = selection.isCollapsed ? null : selection.getRangeAt(0);
    const apart = (range) => !selected || range.compareBoundaryPoints(Range.END_TO_START, selected) >= 0 || range.compareBoundaryPoints(Range.START_TO_END, selected) <= 0;
    CSS.highlights.set("folha", new Highlight(...painted.filter(apart)));
  }
  document.addEventListener("selectionchange", paint);

  // A word as keyboards type it finds the printed one: straight quotes the curly ones, and a plain letter the accented ones.
  // The text itself stays as it is, or the offsets would move.
  const accented = new Map();
  for (let code = 0xc0; code < 0x1f00; code += code === 0x24f ? 0x1e00 - 0x24f : 1) {
    const letter = String.fromCharCode(code), plain = letter.normalize("NFD")[0].toLowerCase();
    if (plain !== letter.toLowerCase()) accented.set(plain, (accented.get(plain) ?? "") + letter);
  }
  const printed = { "'": "['‘’ʼ]", '"': '["“”„«»]', "-": "[-‐‑]" };
  const literal = (text) => text.replace(/[\\^$.*+?()[\]{}|/]/g, "\\$&");
  // Some letters of Bengali, Hindi and Hebrew change when they are put together, so the word is also searched as it came.
  function likeTyped(word) {
    return [...word.normalize("NFC")].map((letter) => {
      if (printed[letter]) return printed[letter];
      const others = accented.get(letter.toLowerCase());
      if (others) return `[${letter}${others}]\\p{M}*`;
      const apart = letter.normalize("NFD");
      return apart === letter ? literal(letter) : `(?:${letter}|${apart})`;
    }).join("\u00ad?");
  }

  const ready = () => "folha" in document.documentElement.dataset;

  globalThis.folha = {
    go,
    relayout,
    // Starts choosing text, from what is selected or the first sentence of the page. False if there is none.
    choose(mouse = false) {
      pointed = mouse;
      split();
      if (!parts.length) return false;
      const selection = getSelection();
      exact = selection.isCollapsed ? null : adopt(selection.getRangeAt(0));
      const from = exact ? exact[0] : offsetOf(page);
      const first = parts.findIndex(([at, length]) => (exact ? at + length > from : at >= from));
      anchor = head = first < 0 ? parts.length - 1 : first;
      select(...chosen());
      picking = true;
      tell();
      return true;
    },
    move(step, extend) {
      exact = null;
      pointed = false;
      head = Math.min(Math.max(head + step, 0), parts.length - 1);
      if (!extend) anchor = head;
      select(...chosen());
      const target = pageOf(parts[head][0]);
      if (target !== page) open(target);
      else tell();
    },
    chosen() {
      const [from, length] = chosen();
      const code = parts.slice(Math.min(anchor, head), Math.max(anchor, head) + 1).every((part) => part[2]);
      const text = textOf(document.body).slice(from, from + length);
      return JSON.stringify([from, length, code ? text : tidy(text).trim()]);
    },
    // The text the choice is in the middle of.
    around() {
      const [from, length] = chosen();
      return tidy(textOf(document.body).slice(Math.max(0, from - 700), from + length + 700)).trim();
    },
    // Links on the page, or only the one to an address, as [address, label, is a note].
    links(only) {
      const origin = left();
      const here = (link) => {
        const box = link.getClientRects()[0];
        return box && column(box.left, origin) === page;
      };
      const seen = new Set(), found = [];
      for (const link of document.querySelectorAll("a")) {
        const label = tidy(link.textContent).trim(), href = hrefOf(link);
        if (href == null || !label) continue;
        const url = addressOf(href);
        if (seen.has(url) || (only ? url !== only : !here(link))) continue;
        seen.add(url);
        found.push([url, label, marksNote(link)]);
      }
      return JSON.stringify(found);
    },
    // What is at the other end of each link. The files of other chapters come as { path: [type, source] }.
    previews(links, files) {
      const parsed = new Map([[location.pathname, document]]);
      return JSON.stringify(links.map(([href, label, note]) => {
        const url = new URL(href);
        if (url.protocol !== "folha:") return url.href;
        if (!parsed.has(url.pathname) && files[url.pathname]) {
          const [mime, source] = files[url.pathname];
          parsed.set(url.pathname, new DOMParser().parseFromString(source, mime));
        }
        const root = parsed.get(url.pathname);
        const text = root ? textAt(root, decodeURIComponent(url.hash.slice(1)), note ? 1200 : 160) : "";
        // The note starts with its own number, which is already beside it.
        const number = label.replace(/[^\p{L}\p{N}*†‡§]/gu, "");
        const own = note && text.match(/^[[(]?([\d*†‡§]+)[\])]?[.:]?\s+/);
        return own && own[1] === number ? text.slice(own[0].length) : text;
      }));
    },
    // The different words on the page, in order.
    words() {
      const next = page + 1 < pages ? offsetOf(page + 1) : undefined;
      const text = textOf(document.body).slice(offsetOf(page), next).toLowerCase();
      return JSON.stringify([...new Set(text.match(/\p{L}[\p{L}'’-]*/gu) ?? [])]);
    },
    unselect() {
      picking = false;
      getSelection().removeAllRanges();
    },
    paint(highlights) {
      painted = highlights.map(([from, length]) => rangeAt(from, length)).filter(Boolean);
      paint();
    },
    // How many of these elements, in order, start on this page or before it. Without this page, only before it.
    reached(ids, here = true) {
      const origin = left();
      const after = ids.findIndex((id) => {
        const element = id && document.getElementById(id);
        const at = element ? column(element.getBoundingClientRect().left, origin) : 0;
        return here ? at > page : at >= page;
      });
      return after < 0 ? ids.length : after;
    },
    // Chapters are parsed like the page is, so that offsets match.
    search(chapters, words, limit) {
      const wanted = new RegExp([likeTyped, literal].map((as) => words.trim().split(/\s+/).map(as).join("\\s+")).join("|"), "giu");
      const hits = [];
      for (const [chapter, mime, source] of chapters) {
        const body = new DOMParser().parseFromString(source, mime).body;
        if (!body) continue;
        const text = textOf(body);
        for (const { index, 0: hit } of text.matchAll(wanted)) {
          if (hits.length === limit) return JSON.stringify(hits);
          const end = index + hit.length;
          hits.push([chapter, index / text.length, index, hit.length, tidy(text.slice(Math.max(0, index - 40), index)).trimStart(),
            tidy(hit), tidy(text.slice(end, end + 80)).trimEnd()]);
        }
      }
      return JSON.stringify(hits);
    },
    turn(step) {
      const next = page + step;
      if (next < 0 || next >= pages) send({ turn: step });
      else {
        drop();
        select();
        open(next);
      }
    },
  };

  document.addEventListener("click", (event) => {
    const link = event.target.closest?.("a");
    const href = link && hrefOf(link);
    if (href == null) {
      // The margins turn the page. Inside the text a click may be the start of a selection.
      const side = parseFloat(getComputedStyle(document.body).paddingLeft);
      const step = event.clientX < side ? -1 : event.clientX > innerWidth - side ? 1 : 0;
      if (step && ready() && getSelection().isCollapsed) folha.turn(step);
      return;
    }
    event.preventDefault();
    send({ link: addressOf(href), note: marksNote(link) });
  }, true);

  // Choosing with the mouse ends like choosing with the keys. Two clicks are for the dictionary.
  document.addEventListener("mousedown", drop);
  document.addEventListener("mouseup", (event) => {
    if (event.button || event.detail > 1 || !ready()) return;
    // A click inside the selection only undoes it after this.
    setTimeout(() => {
      if (getSelection().toString().trim() && folha.choose(true)) send({ picked: true });
    });
  });

  document.addEventListener("dblclick", () => {
    const word = getSelection().toString().trim();
    if (/^\p{L}[\p{L}'’-]*$/u.test(word)) send({ word });
  });

  // One page for each move of the wheel or the fingers, however long it goes on.
  let lastWheel = 0;
  addEventListener("wheel", (event) => {
    const started = event.timeStamp - lastWheel > 150;
    lastWheel = event.timeStamp;
    if (started && ready() && event.deltaY) folha.turn(Math.sign(event.deltaY));
  }, { passive: true });

  function relayout() {
    if (!ready()) return;
    ink();
    measure();
    show(pageOf(offset));
  }
  addEventListener("resize", relayout);
  document.fonts.addEventListener("loadingdone", relayout);

  // The browser scrolls to a link focused with Tab, on top of our own offset.
  addEventListener("scroll", () => scrollTo(0, 0));

  // Images and fonts change where the pages break.
  const loaded = new Promise((done) => {
    if (document.readyState === "complete") done();
    else addEventListener("load", done, { once: true });
  });
  loaded.then(() => {
    markCode();
    freeSizes();
    ink();
    // Many books have titles that are only short paragraphs in bold.
    for (const bold of document.querySelectorAll("p > b:only-child, p > strong:only-child")) {
      const text = bold.textContent.trim();
      if (text && text.length < 120 && text === bold.parentElement.textContent.trim()) bold.parentElement.dataset.title = "";
    }
    // The layout is what asks for the fonts.
    measure();
    return document.fonts.ready;
  }).then(() => {
    // Revealing it lays the page out again, so it comes before measuring. Nothing is painted in between.
    document.documentElement.dataset.folha = "";
    measure();
    go(location.search);
  });
})();
