// The app's themes, from src/theme.rs.
const THEMES = [
  ["Paper", "#fffcf0", "#100f0f"], ["Sepia", "#f4ecd8", "#4a3a2a"], ["White", "#ffffff", "#000000"],
  ["Rosé Pine Dawn", "#faf4ed", "#575279"], ["Catppuccin Latte", "#eff1f5", "#4c4f69"],
  ["Tokyo Night", "#1a1b26", "#a9b1d6"], ["Catppuccin", "#1e1e2e", "#cdd6f4"], ["Gruvbox", "#282828", "#d4be98"],
  ["Nord", "#2e3440", "#d8dee9"], ["Everforest", "#2d353b", "#d3c6aa"], ["Kanagawa", "#1f1f28", "#dcd7ba"],
  ["Retro 82", "#05182e", "#f6dcac"], ["Black", "#000000", "#ffffff"],
];
const FIRST_DARK = 5;
const COATS = [
  "repeating-linear-gradient(135deg, var(--fg) 0 1px, transparent 1px 5px)",
  "radial-gradient(var(--fg) 1px, transparent 1.2px) 0 0 / 4px 4px",
  "repeating-linear-gradient(90deg, var(--fg) 0 1px, transparent 1px 5px)",
  "none",
  "repeating-linear-gradient(0deg, var(--fg) 0 1px, transparent 1px 5px)",
];
const root = document.documentElement;
const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
const touch = matchMedia("(pointer: coarse)").matches;

/** The home's shelf, drawn like in src/shelf.rs and src/pen.rs. */
const shelf = (() => {
  // Side of the square that repeats, and whether a dot of it has ink.
  const GRAY = [4, (x, y) => (x < 2) === (y < 2)], HATCH = [6, (x, y) => (x + y) % 6 < 2], COLUMNS = [5, (x) => x < 2];
  // How wide the spine and the cover are, how tall the spine is, its pattern, its title and how much was read.
  const BOOKS = [
    [79.5, 270, 1, GRAY, 20, ["Walden, and On The Duty", "Of Civil Disobedience"], .245],
    [85.5, 254, .965, HATCH, 22, ["Pride and Prejudice"], .08],
    [78, 263, .965, null, 22, ["The Adventures of", "Sherlock Holmes"], .013],
    [102, 255, 1, GRAY, 22, ["Moby Dick; Or, The", "Whale"], .116],
    [93.5, 248, .93, HATCH, 22, ["Jane Eyre: An", "Autobiography"], .547],
    [59, 286, .93, COLUMNS, 18, ["Alice's Adventures in", "Wonderland"]],
    [72, 258, .895, GRAY, 19, ["Frankenstein; or, The", "modern Prometheus"]],
    [76.5, 246, .895, HATCH, 22, ["Meditations"]],
    [68, 262, .93, GRAY, 22, ["The Art of War"]],
  ];
  const ARTICLES = [[.745, "A Modest Proposal / F…"], [.88, "Common Sense"], [.79, "On the Duty of Civil Di…"]];
  const [WIDE, TALL, ABOVE, SHADOW, BOX, FRONT] = [1192, 406, 12, 10, 135, 78];
  const [AFTER_SPINE, AFTER_COVER] = [9, 4];
  const element = document.querySelector(".shelf");
  const canvas = element.firstElementChild;
  const pen = canvas.getContext("2d");
  let ink = "", dark = false, front = -1, book = 0, frame = 0, last = 0;
  // From the spine, 0, to the cover, 1; and how far the articles, which come after the books, are out of their box.
  const open = [...BOOKS, ...ARTICLES].map(() => 0);

  // The gray covers side by side, twice as big, or a bit less for a phone.
  let covers = null, drawn = {};
  const redraw = () => { drawn = {}; draw(); };
  const ready = Promise.all([
    fetch(touch ? "img/covers-phone.webp" : "img/covers.webp").then((answer) => answer.blob()).then(createImageBitmap).then((image) => (covers = image)),
    document.fonts.load('700 22px "Courier Prime"'), document.fonts.load('14px "Courier Prime"'),
  ]).catch(() => {}).then(redraw);

  /** Atkinson's dithering, as in src/dither.rs: each dot passes part of its error on to the ones around it. */
  function dots({ data, width, height }) {
    const grays = new Float32Array(width * height);
    for (let i = 0; i < grays.length; i++) grays[i] = data[i * 4];
    const [red, green, blue] = [1, 3, 5].map((at) => parseInt(ink.slice(at, at + 2), 16));
    for (let i = 0; i < grays.length; i++) {
      const lit = grays[i] >= 128, x = i % width;
      const error = (grays[i] - (lit ? 255 : 0)) / 8;
      if (x + 1 < width) { grays[i + 1] += error; grays[i + width + 1] += error; }
      if (x + 2 < width) grays[i + 2] += error;
      if (x > 0) grays[i + width - 1] += error;
      grays[i + width] += error;
      grays[i + 2 * width] += error;
      data.set([red, green, blue, lit === dark ? 255 : 0], i * 4);
    }
  }

  /** A picture made for the pixels of this screen, because resizing dots blurs them. Paper is see-through. */
  function piece(name, width, paint) {
    if (drawn[name]) return drawn[name];
    const scale = canvas.height / TALL, at = (size) => Math.round(size * scale);
    const grain = Math.max(1, Math.round(devicePixelRatio));
    const picture = Object.assign(document.createElement("canvas"), { width: Math.max(1, at(width)), height: canvas.height });
    const brush = picture.getContext("2d");
    brush.fillStyle = ink;
    // By their edges, so that what ends together stays together.
    const box = (x, y, wide, tall) => [at(x), at(y), at(x + wide) - at(x), at(y + tall) - at(y)];
    const tools = {
      brush, box, grain,
      block: (...place) => brush.fillRect(...box(...place)),
      clear: (...place) => brush.clearRect(...box(...place)),
      frame(x, y, wide, tall, line) {
        const [left, top, w, h] = box(x, y, wide, tall), thick = Math.max(1, at(line));
        for (const side of [[left, top, w, thick], [left, top + h - thick, w, thick], [left, top, thick, h], [left + w - thick, top, thick, h]]) brush.fillRect(...side);
      },
      pattern([side, lit], ...place) {
        const tile = Object.assign(document.createElement("canvas"), { width: side * grain, height: side * grain });
        const dot = tile.getContext("2d");
        dot.fillStyle = ink;
        for (let i = 0; i < side * side; i++) if (lit(i % side, Math.floor(i / side))) dot.fillRect((i % side) * grain, Math.floor(i / side) * grain, grain, grain);
        const [x, y, wide, tall] = box(...place);
        brush.save();
        brush.translate(x, y);
        brush.fillStyle = brush.createPattern(tile, "repeat");
        brush.fillRect(0, 0, wide, tall);
        brush.restore();
      },
      ribbon(x, y, wide, tall) {
        const shape = (x, wide, tall) => {
          brush.beginPath();
          for (const [px, py] of [[x, y], [x + wide, y], [x + wide, y + tall], [x + wide / 2, y + tall - wide / 2], [x, y + tall]]) brush.lineTo(px * scale, py * scale);
          brush.fill();
        };
        brush.globalCompositeOperation = "destination-out";
        shape(x - 2, wide + 4, tall + 3);
        brush.globalCompositeOperation = "source-over";
        shape(x, wide, tall);
      },
      /** Lines of text and the room they take. */
      text(lines, size, bold) {
        brush.font = `${bold ? 700 : 400} ${size * scale}px "Courier Prime", monospace`;
        const { fontBoundingBoxAscent: up, fontBoundingBoxDescent: down } = brush.measureText("0");
        const [line, long] = [(up + down) / scale, Math.max(...lines.map((text) => brush.measureText(text).width)) / scale];
        const put = () => lines.forEach((text, i) => brush.fillText(text, 0, up + i * (line - 1) * scale));
        return {
          long, across: lines.length * line - (lines.length - 1),
          put(x, y) { brush.save(); brush.translate(at(x), at(y)); put(); brush.restore(); },
          /** From the top down, with the top of the letters to the right. */
          down(x, y) { brush.save(); brush.translate(at(x), at(y)); brush.rotate(Math.PI / 2); put(); brush.restore(); },
        };
      },
    };
    paint(tools);
    return (drawn[name] = picture);
  }

  function spine(i) {
    const [wide, , share, coat, size, title, read] = BOOKS[i];
    return piece(`spine ${i}`, wide, ({ block, clear, frame, pattern, ribbon, text }) => {
      const tall = Math.round((TALL - ABOVE) * share), top = TALL - tall;
      if (coat) pattern(coat, 0, top, wide, tall);
      frame(0, top, wide, tall, 2);
      for (const [y, line] of [[16, 2], [22, 1], [tall - 46, 1], [tall - 41, 2]]) block(0, top + y, wide, line);
      const letters = text(title, size, true);
      const x = (wide - (read === undefined ? 0 : 12)) / 2, y = top + 42;
      if (coat) {
        const label = [x - letters.across / 2 - 4, y - 9, letters.across + 8, letters.long + 18];
        clear(...label);
        frame(...label, 1);
      }
      letters.down(x + letters.across / 2, y);
      if (read !== undefined) ribbon(wide - 13, top - 8, 7, 14 + (tall - 22) * read);
    });
  }

  function cover(i) {
    const [, wide, , , , , read] = BOOKS[i];
    return piece(`cover ${i}`, wide + SHADOW, ({ brush, box, grain: coarse, clear, frame, pattern, ribbon }) => {
      const tall = TALL - ABOVE;
      // A phone's cover is small and its pixels too: finer dots, or the titles can't be read.
      const grain = touch ? Math.max(1, Math.round(coarse / 2.1)) : coarse;
      pattern(GRAY, SHADOW, ABOVE + SHADOW, wide, tall - SHADOW);
      clear(0, ABOVE, wide, tall);
      if (covers) {
        const [x, y, w, h] = box(0, ABOVE, wide, tall);
        const small = Object.assign(document.createElement("canvas"), { width: Math.ceil(w / grain), height: Math.ceil(h / grain) });
        const press = small.getContext("2d", { willReadFrequently: true });
        press.imageSmoothingQuality = "high";
        const before = BOOKS.slice(0, i).reduce((sum, book) => sum + book[1], 0);
        const size = covers.height / tall;
        press.drawImage(covers, before * size, 0, wide * size, covers.height, 0, 0, small.width, small.height);
        const image = press.getImageData(0, 0, small.width, small.height);
        dots(image);
        press.putImageData(image, 0, 0);
        brush.save();
        brush.beginPath();
        brush.rect(x, y, w, h);
        brush.clip();
        brush.imageSmoothingEnabled = false;
        brush.drawImage(small, x, y, small.width * grain, small.height * grain);
        brush.restore();
      }
      frame(0, ABOVE, wide, tall, 4);
      if (read !== undefined) ribbon(wide - 46, 0, 20, 62);
    });
  }

  function article(i, chosen) {
    const [share, title] = ARTICLES[i];
    return piece(`article ${i} ${chosen}`, 27, ({ brush, block, frame, text }) => {
      const tall = Math.round((TALL - ABOVE) * share), top = TALL - tall;
      if (chosen) {
        block(2, top + 2, 23, tall - 2);
        brush.globalCompositeOperation = "destination-out";
      } else frame(0, top, 27, tall + 4, 2);
      const letters = text([title], 14, false);
      letters.down((27 + letters.across) / 2, top + 14);
    });
  }

  function boxFront() {
    return piece("box", BOX, ({ frame, text }) => {
      const top = TALL - FRONT;
      frame(0, top, BOX, FRONT + 4, 2);
      const name = text(["Articles"], 17, true);
      const [x, y] = [(BOX - name.long) / 2, top + (FRONT - name.across) / 2];
      frame(x - 12, y - 7, name.long + 24, name.across + 14, 1);
      name.put(x, y);
    });
  }

  function draw() {
    if (!canvas.width || !ink) return;
    const scale = canvas.height / TALL;
    const put = (picture, x, shown, up = 0) => {
      if (shown * scale >= 1) pen.drawImage(picture, Math.round(x * scale), -Math.round(up * scale), Math.round(shown * scale), canvas.height);
    };
    pen.clearRect(0, 0, canvas.width, canvas.height);
    // Books turning together share the room of one open cover, and the row doesn't swell.
    const shares = Math.max(1, BOOKS.reduce((sum, _, i) => sum + Math.sin(open[i] * Math.PI / 2), 0));
    let x = 0;
    BOOKS.forEach((_, i) => {
      const turned = open[i];
      // The cover grows from the spine's place. The spine only fades: squeezed beside the cover, it drew the eye.
      const wide = BOOKS[i][0] + (BOOKS[i][1] + SHADOW - BOOKS[i][0]) * Math.sin(turned * Math.PI / 2) / shares;
      const shown = Math.min(1, turned / .4);
      pen.globalAlpha = shown;
      if (shown) put(cover(i), x, wide);
      pen.globalAlpha = 1 - shown;
      if (shown < 1) put(spine(i), x, BOOKS[i][0]);
      pen.globalAlpha = 1;
      x += wide + AFTER_SPINE + (AFTER_COVER - AFTER_SPINE) * turned;
    });
    const box = canvas.width / scale - BOX, top = Math.round((TALL - FRONT) * scale);
    ARTICLES.forEach((_, i) => put(article(i, BOOKS.length + i === front), box + 16 + 35 * i, 27, open[BOOKS.length + i] * ABOVE));
    pen.clearRect(Math.round(box * scale), top, canvas.width, canvas.height - top);
    put(boxFront(), box, BOX);
  }
  function turn(now) {
    // From where each book is, so that a quick mouse never makes one jump.
    const near = 1 - Math.exp(-Math.min(50, now - last) / 75);
    last = now;
    let moving = false;
    open.forEach((turned, i) => {
      const target = i === front || i === book ? 1 : 0;
      open[i] = Math.abs(target - turned) < .002 ? target : turned + (target - turned) * near;
      moving ||= open[i] !== target;
    });
    draw();
    frame = moving ? requestAnimationFrame(turn) : 0;
  }
  function show(i, still) {
    if (i === front) return;
    front = i;
    // The last book stays open while an article is out.
    if (i < BOOKS.length) book = i;
    if (still) {
      open.forEach((_, j) => (open[j] = j === front || j === book ? 1 : 0));
      return draw();
    }
    if (frame) return;
    last = performance.now();
    frame = requestAnimationFrame(turn);
  }

  // Each book answers to a fixed strip, always inside its open cover: the books move, but the choice doesn't shake.
  let row = 0;
  const lefts = BOOKS.map(([wide]) => { const left = row; row += wide + AFTER_SPINE; return left; });
  const strips = lefts.map((left) => (left * (lefts.at(-1) + BOOKS.at(-1)[1])) / row);
  const place = (event) => (event.clientX - canvas.getBoundingClientRect().left) * TALL / canvas.clientHeight;
  const boxAt = () => canvas.clientWidth * TALL / canvas.clientHeight - BOX;
  const articleAt = (x) => Math.min(ARTICLES.length - 1, Math.max(0, Math.floor((x - 12) / 35)));
  element.addEventListener("pointermove", (event) => {
    if (event.pointerType !== "mouse") return;
    const x = place(event);
    const inBox = x - boxAt();
    if (inBox >= 0) show(BOOKS.length + articleAt(inBox));
    else if (x < strips.at(-1) + BOOKS.at(-1)[1]) show(Math.max(0, strips.findLastIndex((left) => x >= left)));
  });
  // A finger points at what it sees.
  element.addEventListener("click", (event) => {
    if (event.pointerType === "mouse") return;
    let x = place(event);
    if (x >= boxAt()) return show(BOOKS.length + articleAt(x - boxAt()), still);
    const i = BOOKS.findIndex(([spine, cover], i) => (x -= i === book ? cover + SHADOW + AFTER_COVER : spine + AFTER_SPINE) < 0);
    if (i < 0) return;
    if (room() > 0) goTo(stops()[i]);
    show(i, still);
  });
  // On a phone the row scrolls, and each book opens when it gets to the left, where the first one is.
  const room = () => element.scrollWidth - element.clientWidth;
  const stops = () => {
    const scale = canvas.clientHeight / TALL, fit = Math.min(1, room() / (lefts.at(-1) * scale));
    return lefts.map((left) => left * scale * fit);
  };
  let going = false;
  const goTo = (left) => {
    if (Math.abs(left - element.scrollLeft) < 1) return;
    going = true;
    element.scrollTo({ left, behavior: still ? "instant" : "smooth" });
  };
  const nearest = () => stops().reduce((best, stop, i, all) => (Math.abs(stop - element.scrollLeft) < Math.abs(all[best] - element.scrollLeft) ? i : best), 0);
  element.addEventListener("scroll", () => { if (room() > 0 && !going) show(nearest(), still); }, { passive: true });
  element.addEventListener("pointerdown", () => (going = false));
  // It stops with the cover whole, but the articles after the last book can stay in view.
  element.addEventListener("scrollend", () => {
    const arrived = going;
    going = false;
    if (!arrived && room() > 0 && element.scrollLeft < stops().at(-1)) goTo(stops()[nearest()]);
  });
  element.addEventListener("keydown", (event) => {
    const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
    if (!step || event.ctrlKey || event.altKey || event.metaKey) return;
    event.preventDefault();
    show(Math.min(open.length - 1, Math.max(0, front + step)), still);
    if (room() > 0) goTo(stops()[front] ?? room());
  });

  // As many pixels as the screen gives it, or the browser would resize the dots.
  const exact = "devicePixelContentBoxSize" in ResizeObserverEntry.prototype;
  new ResizeObserver(([entry]) => {
    const [wide, tall] = exact
      ? [entry.devicePixelContentBoxSize[0].inlineSize, entry.devicePixelContentBoxSize[0].blockSize]
      : [entry.contentRect.width, entry.contentRect.height].map((size) => Math.round(size * devicePixelRatio));
    if (canvas.width === wide && canvas.height === tall) return;
    [canvas.width, canvas.height] = [wide, tall];
    redraw();
  }).observe(canvas, { box: exact ? "device-pixel-content-box" : "content-box" });

  return {
    wear(color, isDark) { [ink, dark] = [color, isDark]; redraw(); },
    /** The first book turns when the shelf is ready. */
    begin() {
      if (still) return show(0, true);
      ready.then(() => setTimeout(() => { if (front < 0) show(0); }, 350));
    },
  };
})();

function wear(i) {
  const [, paper, ink] = THEMES[i];
  root.style.setProperty("--paper", paper);
  root.style.setProperty("--ink", ink);
  root.classList.toggle("dark", i >= FIRST_DARK);
  for (const meta of document.querySelectorAll("meta[name=theme-color]")) meta.content = paper;
  shelf.wear(ink, i >= FIRST_DARK);
}

const start = matchMedia("(prefers-color-scheme: dark)").matches ? FIRST_DARK : 0;
THEMES.forEach(([name, paper, ink], i) => {
  const spine = document.createElement("label");
  spine.style.cssText = `--bg: ${paper}; --fg: ${ink}; --coat: ${COATS[i % COATS.length]}; --tall: ${(i * 17) % 26}; --i: ${i}`;
  const input = Object.assign(document.createElement("input"), { type: "radio", name: "theme", checked: i === start });
  input.addEventListener("change", () => wear(i));
  const title = Object.assign(document.createElement("span"), { textContent: name });
  spine.append(input, title);
  document.getElementById("spines").append(spine);
  // On a phone they take two shelves.
  if (i === 6) document.getElementById("spines").append(Object.assign(document.createElement("div"), { className: "board" }));
});
wear(start);
shelf.begin();

for (const pre of document.querySelectorAll("pre")) {
  const button = Object.assign(document.createElement("button"), { type: "button", textContent: "copy" });
  button.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(pre.querySelector("code").textContent);
      button.textContent = "copied";
    } catch {
      getSelection().selectAllChildren(pre.querySelector("code"));
      button.textContent = "press ctrl+c";
    }
    setTimeout(() => (button.textContent = "copy"), 2000);
  });
  pre.append(button);
}

// The phone's own way to send a link: to a message, a note or the computer. Without it, the link is copied; without that, it's an email.
for (const link of document.querySelectorAll(".send")) {
  const label = link.firstElementChild, says = label.textContent;
  link.addEventListener("click", async (event) => {
    event.preventDefault();
    const url = document.querySelector("link[rel=canonical]").href;
    try {
      if (navigator.share) return await navigator.share({ title: "folha: a bookshelf for your Linux desktop", url });
    } catch (error) {
      if (error.name === "AbortError") return;
    }
    try {
      await navigator.clipboard.writeText(url);
      label.textContent = "Link copied";
      setTimeout(() => (label.textContent = says), 2000);
    } catch {
      location.href = link.href;
    }
  });
}

// Without an answer from GitHub, the buttons have no number.
fetch("https://api.github.com/repos/PMota173/folha").then((answer) => answer.json()).then(({ stargazers_count: stars }) => {
  if (!Number.isInteger(stars)) return;
  for (const count of document.querySelectorAll(".count")) {
    count.textContent = stars.toLocaleString("en");
    count.hidden = false;
  }
}).catch(() => {});

/** Calls `then` the first time a good part of the element is on the screen. */
function whenSeen(element, then) {
  const watch = new IntersectionObserver(([entry]) => {
    if (!entry.isIntersecting) return;
    watch.disconnect();
    then();
  }, { rootMargin: "0px 0px -20% 0px" });
  watch.observe(element);
}

// The other half of the pictures, so that changing the paper doesn't blink. Who never gets to the themes doesn't need it.
whenSeen(document.getElementById("spines"), () => {
  const other = start === FIRST_DARK ? "light" : "dark";
  new Image().src = `img/review-${other}.webp`;
});

if (!still) {
  for (const element of document.querySelectorAll(".row .shot, #spines")) {
    element.classList.add("waiting");
    whenSeen(element, () => element.classList.remove("waiting"));
  }
}

// Pages in each chapter of Walden, 300 words each, and the most squares a chapter gets, like in the app.
const CHAPTERS = [
  ["Economy", 89], ["Where I Lived, and What I Lived For", 21], ["Reading", 13], ["Sounds", 20], ["Solitude", 12],
  ["Visitors", 16], ["The Bean-Field", 13], ["The Village", 7], ["The Ponds", 34], ["Baker Farm", 9],
  ["Higher Laws", 15], ["Brute Neighbors", 16], ["House-Warming", 20], ["Former Inhabitants and Winter Visitors", 16],
  ["Winter Animals", 13], ["The Pond in Winter", 18], ["Spring", 23], ["Conclusion", 16], ["Civil Disobedience", 26],
];
const SQUARES = 30;
const PAGES = CHAPTERS.reduce((sum, [, pages]) => sum + pages, 0);
const MINUTES = 300 / 230;

/** The book to scale: a block for each chapter, filled up to `at`, from 0 to 1. */
function rule(ruler, parts, at) {
  const total = parts.reduce((sum, part) => sum + part, 0);
  let before = 0;
  ruler.style.setProperty("--at", `${at * 100}%`);
  ruler.replaceChildren(...parts.map((part) => {
    const block = document.createElement("i");
    block.style.cssText = `--part: ${part}; --fill: ${Math.min(1, Math.max(0, (at * total - before) / part)) * 100}%`;
    before += part;
    return block;
  }));
}
const walden = CHAPTERS.map(([, pages]) => pages);
for (const ruler of document.querySelectorAll(".ruler[data-at]")) rule(ruler, [9, 8, 9, 10, 9, 9, 8, 9, 9, 4, 2], ruler.dataset.at / 100);

{ // The page to highlight.
  const page = document.getElementById("page");
  const bar = page.querySelector(".bar");
  const sentences = [...page.querySelectorAll("p span")];
  const last = sentences.length - 1;
  let picked = [0, 0]; // The first and the last sentence, or null.
  let kept = [];
  let dragging = null;

  const inside = (i, range) => range && i >= Math.min(...range) && i <= Math.max(...range);

  /** Keys that are also buttons, like in the app's footers. */
  function hints(...all) {
    bar.replaceChildren(...all.map(([key, does, act]) => {
      const button = Object.assign(document.createElement("button"), { type: "button" });
      button.append(Object.assign(document.createElement("b"), { textContent: key }), ` ${does}`);
      button.addEventListener("click", () => { act(); page.focus({ preventScroll: true }); });
      return button;
    }));
  }

  function show() {
    sentences.forEach((sentence, i) => {
      sentence.classList.toggle("picked", !!inside(i, picked));
      sentence.classList.toggle("kept", kept.some((range) => inside(i, range)));
    });
    if (picked) hints(["enter", "highlights", keep], ["↑ ↓", "choose", () => move(1)], ["esc", "back", leave]);
    else if (touch) bar.replaceChildren();
    else hints(["v", "highlight", pick]);
  }
  function pick() { picked = [0, 0]; show(); }
  function leave() { picked = null; show(); }
  function move(step, extend) {
    const end = Math.min(last, Math.max(0, picked[1] + step));
    picked = [extend ? picked[0] : end, end];
    show();
  }
  function keep() {
    const range = [Math.min(...picked), Math.max(...picked)];
    kept = kept.filter(([from, to]) => to < range[0] || from > range[1]).concat([range]).sort((a, b) => a[0] - b[0]);
    leave();
    seeIt();
    list(range);
  }
  function seeIt() {
    bar.append(Object.assign(document.createElement("a"), { href: "#highlights", textContent: "see it in your highlights" }));
  }
  /** A finger highlights with one tap, and the same tap takes it back. */
  function tap(i) {
    if (!kept.some((range) => inside(i, range))) { picked = [i, i]; return keep(); }
    kept = kept.filter((range) => !inside(i, range));
    leave();
    if (kept.length) seeIt();
    list();
  }

  function list(newest) {
    const title = Object.assign(document.createElement("h3"), { textContent: "Walden" });
    const ruler = Object.assign(document.createElement("div"), { className: "ruler" });
    rule(ruler, walden, .25);
    const passages = kept.map((range) => {
      const passage = document.createElement("div");
      passage.className = range === newest ? "passage new" : "passage";
      const text = document.createElement("div");
      const words = Object.assign(document.createElement("span"), { className: "words", textContent: sentences.slice(range[0], range[1] + 1).map((s) => s.textContent).join("").trim() });
      text.append(words, Object.assign(document.createElement("small"), { textContent: "Where I Lived, and What I Lived For · today" }));
      passage.append(Object.assign(document.createElement("span"), { textContent: "25%" }), text);
      return passage;
    });
    document.getElementById("yours").replaceChildren(...(kept.length ? [title, ruler, ...passages] : []));
    document.getElementById("passages").textContent = `${3 + kept.length} passages`;
  }

  page.addEventListener("keydown", (event) => {
    if (event.target !== page || event.ctrlKey || event.altKey || event.metaKey) return;
    const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[event.key];
    if (!picked && event.key === "v") pick();
    else if (picked && step) move(step, event.shiftKey);
    else if (picked && event.key === "Enter") keep();
    else if (picked && (event.key === "Escape" || event.key === "v")) leave();
    else return;
    event.preventDefault();
  });
  sentences.forEach((sentence, i) => {
    // A finger scrolls, so it only taps.
    sentence.addEventListener("pointerdown", (event) => { if (event.pointerType === "mouse" && event.button === 0) { dragging = i; picked = [i, i]; show(); } });
    sentence.addEventListener("pointerenter", () => { if (dragging !== null) { picked = [dragging, i]; show(); } });
    sentence.addEventListener("click", (event) => { if (touch) tap(i); else if (event.pointerType !== "mouse") { picked = [i, i]; show(); } });
  });
  addEventListener("pointerup", () => (dragging = null));
  addEventListener("pointercancel", () => (dragging = null));

  // The color of a passage reaches the next line, whatever the font.
  const text = page.querySelector("p");
  const measure = () => {
    const gap = parseFloat(getComputedStyle(text).lineHeight) - sentences[0].getClientRects()[0].height;
    text.style.setProperty("--reach", `${gap / 2 + parseFloat(getComputedStyle(sentences[0]).paddingTop)}px`);
  };
  new ResizeObserver(measure).observe(text);

  rule(page.querySelector(".ruler"), walden, .25);
  if (touch) {
    page.setAttribute("aria-label", "A page of Walden. Tap a sentence to highlight it.");
    leave();
    // The first one is already highlighted, to show what a tap does.
    whenSeen(text, () => { if (!kept.length) tap(0); });
  } else show();
}

{ // The contents, filled up to where the ruler is.
  const contents = document.getElementById("contents");
  const [ruler, input] = contents.querySelector(".drag").children;
  const time = (pages) => {
    const minutes = Math.round(pages * MINUTES);
    return minutes < 60 ? `${minutes}\u00a0min` : `${Math.floor(minutes / 60)}h\u00a0${minutes % 60}`;
  };
  let start = 0;
  const rows = CHAPTERS.map(([name, pages]) => {
    const row = document.createElement("div");
    const squares = document.createElement("span");
    for (let i = 0; i < Math.min(pages, SQUARES); i++) squares.append(document.createElement("i"));
    row.append(Object.assign(document.createElement("b"), { textContent: name }), document.createElement("u"), squares);
    const chapter = { name, row, squares: [...squares.children], start, pages };
    row.addEventListener("click", () => { stop(); show(chapter.start); });
    start += pages;
    return chapter;
  });
  document.getElementById("chapters").append(...rows.map(({ row }) => row));
  input.max = PAGES;

  function show(at) {
    input.value = at;
    const percent = Math.round((at / PAGES) * 100);
    const now = rows.findLast((chapter) => at >= chapter.start);
    rule(ruler, walden, at / PAGES);
    for (const { row, squares, start, pages } of rows) {
      const full = Math.floor(((at - start) / pages) * squares.length);
      row.classList.toggle("now", row === now.row);
      squares.forEach((square, i) => square.classList.toggle("full", i < full));
    }
    const left = at === PAGES ? "finished" : `~${time(now.start + now.pages - at)} left in the chapter\u00a0· ~${time(PAGES - at)} in the book`;
    document.getElementById("read").textContent = `${percent}% of ${PAGES} pages`;
    document.getElementById("left").textContent = left;
    input.setAttribute("aria-valuetext", `${percent}%, ${now.name}, ${left}`);
  }

  // It reads up to a quarter by itself, until someone takes the ruler.
  const stopAt = Math.round(PAGES / 4);
  let frame = 0;
  const stop = () => { cancelAnimationFrame(frame); frame = -1; };
  input.addEventListener("input", () => { stop(); show(+input.value); });
  // A finger drags anywhere on the ruler, and moving up or down still scrolls.
  const drag = input.parentElement;
  const follow = (event) => {
    const { left, width } = ruler.getBoundingClientRect();
    stop();
    show(Math.round(PAGES * Math.min(1, Math.max(0, (event.clientX - left) / width))));
  };
  if (touch) {
    let from = null, sideways = false;
    drag.addEventListener("pointerdown", ({ clientX, clientY }) => { from = [clientX, clientY]; sideways = false; });
    drag.addEventListener("pointermove", (event) => {
      // Once it goes sideways, it is the ruler's.
      if (from) sideways ||= Math.abs(event.clientX - from[0]) > Math.abs(event.clientY - from[1]);
      if (from && sideways) follow(event);
    });
    for (const end of ["pointerup", "pointercancel"]) drag.addEventListener(end, () => (from = null));
    drag.addEventListener("click", follow);
  }
  if (still) show(stopAt);
  else {
    show(0);
    whenSeen(contents, () => {
      if (frame) return;
      const from = performance.now();
      const step = (now) => {
        const done = Math.min(1, Math.max(0, (now - from) / 1400));
        show(Math.round(stopAt * (1 - (1 - done) ** 3)));
        if (done < 1) frame = requestAnimationFrame(step);
      };
      frame = requestAnimationFrame(step);
    });
  }
}
