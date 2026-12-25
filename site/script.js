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

function wear(i) {
  const [, paper, ink] = THEMES[i];
  root.style.setProperty("--paper", paper);
  root.style.setProperty("--ink", ink);
  root.classList.toggle("dark", i >= FIRST_DARK);
  document.querySelector("meta[name=theme-color]").content = paper;
}

const start = matchMedia("(prefers-color-scheme: dark)").matches ? FIRST_DARK : 0;
THEMES.forEach(([name, paper, ink], i) => {
  const spine = document.createElement("label");
  spine.style.cssText = `--bg: ${paper}; --fg: ${ink}; --coat: ${COATS[i % COATS.length]}; --tall: ${(i * 17) % 26}`;
  const input = Object.assign(document.createElement("input"), { type: "radio", name: "theme", checked: i === start });
  input.addEventListener("change", () => wear(i));
  const title = Object.assign(document.createElement("span"), { textContent: name });
  spine.append(input, title);
  document.getElementById("spines").append(spine);
});
wear(start);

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

// The other half of the pictures, so that changing the paper doesn't blink.
addEventListener("load", () => {
  const other = start === FIRST_DARK ? "light" : "dark";
  for (const name of [innerWidth > 760 ? "shelf" : "shelf-small", "page", "highlights", "review", "contents"]) new Image().src = `img/${name}-${other}.webp`;
});
