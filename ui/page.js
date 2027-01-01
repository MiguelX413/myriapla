// Shows the views that the program sends and tells it what the reader does. What to
// show is decided in src/view.rs; only the text size and the selection are kept here.

import { followSelection } from "./selection.js";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const byId = (id) => document.getElementById(id);

let shown = { revision: 0, open_book: null };

async function act(kind, positions = {}) {
  show(await invoke("act", { action: { kind, ...positions } }));
}

/** Makes an element. Text is never read as HTML. */
function element(name, properties = {}, ...children) {
  const made = Object.assign(document.createElement(name), properties);
  made.append(...children);
  return made;
}

/**
 * Gives the parent one child for each item. A child stays as it is if its item does, so
 * that scrolling, selections and focus survive.
 */
function fill(parent, items, build) {
  items.forEach((item, index) => {
    const key = JSON.stringify(item);
    const old = parent.children[index];
    if (old?.itemKey === key) return;
    const made = build(item, index);
    made.itemKey = key;
    if (!old) {
      parent.append(made);
      return;
    }
    const focused = controls(old).indexOf(document.activeElement);
    old.replaceWith(made);
    if (focused >= 0) controls(made)[focused]?.focus();
  });
  while (parent.children.length > items.length) parent.lastElementChild.remove();
}

function controls(parent) {
  return [...parent.querySelectorAll("button, select")];
}

function paragraphs(parent, texts) {
  fill(parent, texts, (text) => element("p", { textContent: text }));
}

function dropDown(choices, chosen, label, onChosen) {
  const select = element("select", { ariaLabel: label });
  select.append(...choices.map((choice) => element("option", { textContent: choice })));
  select.selectedIndex = chosen ?? -1;
  select.addEventListener("change", () => onChosen(select.selectedIndex));
  return select;
}

function button(text, label, enabled, onClick) {
  const made = element("button", { textContent: text, ariaLabel: label, disabled: !enabled });
  made.addEventListener("click", onClick);
  return made;
}

function show(view) {
  // An answer can arrive after something newer.
  if (view.revision < shown.revision) return;
  const before = shown;
  shown = view;

  const arrangement = byId("arrangement");
  fill(arrangement, view.arrangements, (name) => element("option", { textContent: name }));
  arrangement.selectedIndex = view.arrangement ?? -1;
  const dialog = byId("arrangement-dialog");
  fill(byId("arrangements"), view.arrangements, (name, index) =>
    button(name, null, true, () => act("arrange", { arrangement: index })),
  );
  if (view.arrangement === null && !dialog.open) dialog.showModal();
  if (view.arrangement !== null && dialog.open) dialog.close();

  showBooks(view, before);
  paragraphs(byId("notices"), view.notices);
  byId("retry").hidden = !view.can_retry;

  const panels = byId("panels");
  while (panels.children.length > view.panels.length) panels.lastElementChild.remove();
  view.panels.forEach((panel, index) => {
    showPanel(panels.children[index] ?? panels.appendChild(emptyPanel()), panel, index);
  });

  showEditions(view);
}

function showBooks(view, before) {
  const books = byId("books");
  fill(books, view.books, ({ name, depth, heading }, line) => {
    const inside = element(heading ? "span" : "button", { textContent: name, title: name });
    inside.style.setProperty("--depth", depth);
    if (!heading) inside.addEventListener("click", () => act("open-book", { line }));
    return element("li", {}, inside);
  });
  books.querySelector("[aria-current]")?.removeAttribute("aria-current");
  const open = books.children[view.open_book]?.firstElementChild;
  open?.setAttribute("aria-current", "true");
  if (view.open_book !== before.open_book) open?.scrollIntoView({ block: "nearest" });
}

function emptyPanel() {
  return element(
    "section",
    { className: "panel" },
    element("div", { className: "chapter-line" }),
    element("div", { className: "notices" }),
    element(
      "div",
      { className: "scroll", tabIndex: 0 },
      element("div", { className: "headings-line" }),
      element("div", { className: "rows" }),
    ),
  );
}

function showPanel(section, panel, index) {
  const { title, chapter, chapters, headings, notices, rows } = panel;
  const [line, noticeList, scroll] = section.children;
  const [headingLine, rowList] = scroll.children;
  section.style.setProperty("--columns", headings.length);
  section.ariaLabel = title;
  const goTo = (chosen) => act("go-to", { panel: index, chapter: chosen });
  fill(line, [{ title, chapter, chapters }], () =>
    element(
      "div",
      { className: "chapter" },
      element("h1", { textContent: title, title }),
      button("‹", "Previous chapter", chapter > 0, () => goTo(chapter - 1)),
      dropDown(chapters, chapter, "Chapter", goTo),
      button("›", "Next chapter", chapter !== null && chapter + 1 < chapters.length, () =>
        goTo(chapter + 1),
      ),
    ),
  );
  paragraphs(noticeList, notices);
  fill(headingLine, [headings], () =>
    element(
      "div",
      { className: "headings" },
      ...headings.map((heading) => element("div", { textContent: heading })),
    ),
  );
  fill(rowList, rows, (row) => verseRow(row, index));
  selection.refresh();
  if (section.shownTitle !== title) {
    section.shownTitle = title;
    scroll.scrollTop = 0;
  }
}

function verseRow({ label, cells }, panel) {
  const row = element(
    "div",
    { className: "row" },
    element("div", { className: "label", textContent: label }),
  );
  cells.forEach((passages, column) => {
    const cell = element("div", { className: "cell" });
    passages.forEach((passage, place) => {
      const shownPassage = element("div", {
        className: passage.missing ? "passage missing" : "passage",
        dir: passage.right_to_left ? "rtl" : "ltr",
      });
      shownPassage.dataset.edition = `${panel} ${column} ${place}`;
      if (passage.heading) shownPassage.append(element("h2", { textContent: passage.heading }));
      shownPassage.append(
        element("p", {
          className: "text",
          lang: passage.language,
          textContent: passage.missing ? "—" : passage.text,
        }),
      );
      cell.append(shownPassage);
    });
    row.append(cell);
  });
  return row;
}

function showEditions({ columns, problems, editions, placements }) {
  fill(byId("columns"), columns, (name, column) =>
    element(
      "div",
      { className: "line" },
      button("←", `Move column ${column + 1} left`, column > 0, () =>
        act("move-column-left", { column }),
      ),
      element("span", { className: "name", textContent: `${column + 1}. ${name}` }),
    ),
  );
  paragraphs(byId("problems"), problems);
  const lines = editions.map((edition) => ({ ...edition, placements }));
  fill(byId("editions"), lines, ({ name, details, placement }, edition) =>
    element(
      "div",
      { className: "line" },
      element("span", { className: "name" }, name, element("small", { textContent: details })),
      dropDown(placements, placement, name, (chosen) =>
        act("place", { edition, placement: chosen }),
      ),
    ),
  );
}

let textSize = 19;
function resizeText(change) {
  textSize = Math.min(41, Math.max(11, textSize + change));
  document.documentElement.style.setProperty("--text-size", `${textSize}px`);
  byId("smaller").disabled = textSize === 11;
  byId("larger").disabled = textSize === 41;
}

const selection = followSelection(byId("panels"));
byId("arrangement").addEventListener("change", (event) =>
  act("arrange", { arrangement: event.target.selectedIndex }),
);
byId("previous").addEventListener("click", () => act("previous"));
byId("next").addEventListener("click", () => act("next"));
byId("retry").addEventListener("click", () => act("retry"));
byId("smaller").addEventListener("click", () => resizeText(-2));
byId("larger").addEventListener("click", () => resizeText(2));
byId("choose-editions").addEventListener("click", () => byId("editions-dialog").showModal());
// An arrangement has to be chosen.
byId("arrangement-dialog").addEventListener("cancel", (event) => event.preventDefault());

await listen("view", ({ payload }) => show(payload));
await act("show");
