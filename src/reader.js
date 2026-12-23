// Runs in its own world: the book's scripts are off and can't reach this.
// The position is an offset into the chapter's text, so it survives any change of layout.
(() => {
  const send = (message) =>
    webkit.messageHandlers.folha.postMessage(JSON.stringify({ path: location.pathname, ...message }));
  const range = document.createRange();
  let page = 0, pages = 1, offset = 0;

  const left = () => document.body.getBoundingClientRect().left;
  const column = (x, origin) => Math.max(0, Math.floor((x - origin) / innerWidth));

  // Text nodes and images, each with the offset where it starts.
  function* units() {
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT | NodeFilter.SHOW_ELEMENT);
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

  function offsetOf(target) {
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
    range.selectNodeContents(document.body);
    pages = column(range.getBoundingClientRect().right - 1, left()) + 1;
  }

  function show(target) {
    page = Math.min(Math.max(target, 0), pages - 1);
    document.body.style.setProperty("transform", `translateX(${-page * innerWidth}px)`, "important");
    send({ page, pages, offset });
  }

  function open(target) {
    offset = offsetOf(target);
    show(target);
  }

  function openId(id) {
    const element = document.getElementById(id);
    open(element ? column(element.getBoundingClientRect().left, left()) : 0);
  }

  globalThis.folha = {
    turn(step) {
      const next = page + step;
      if (next < 0 || next >= pages) send({ turn: step });
      else open(next);
    },
  };

  document.addEventListener("click", (event) => {
    const link = event.target.closest?.("a");
    const href = link?.getAttribute("href") ?? link?.getAttribute("xlink:href");
    if (href == null) return;
    event.preventDefault();
    const url = new URL(href, document.baseURI);
    if (url.protocol === location.protocol && url.pathname === location.pathname)
      openId(decodeURIComponent(url.hash.slice(1)));
    else send({ link: url.href });
  }, true);

  addEventListener("resize", () => {
    measure();
    show(pageOf(offset));
  });

  // The browser scrolls to a link focused with Tab, on top of our own offset.
  addEventListener("scroll", () => scrollTo(0, 0));

  // Images and fonts change where the pages break.
  const loaded = new Promise((done) => {
    if (document.readyState === "complete") done();
    else addEventListener("load", done, { once: true });
  });
  loaded.then(() => document.fonts.ready).then(() => {
    measure();
    const query = new URLSearchParams(location.search);
    const at = query.get("at");
    if (at === "end") open(pages - 1);
    else if (query.has("id")) openId(query.get("id"));
    else {
      offset = Number(at) || 0;
      show(pageOf(offset));
    }
    document.documentElement.dataset.folha = "";
  });
})();
