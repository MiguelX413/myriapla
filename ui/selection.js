// Keeps a selection in the edition where it began, and copies only that edition.

export function followSelection(page) {
  // The edition's place on the page, or `null` before anything was pressed.
  let edition = null;

  const refresh = () => {
    page.classList.toggle("one-edition", edition !== null);
    for (const passage of page.querySelectorAll(".passage")) {
      passage.classList.toggle("chosen", passage.dataset.edition === edition);
    }
  };

  page.addEventListener("pointerdown", (event) => {
    // Shift extends the selection there is, and other buttons open its menu.
    if (event.button !== 0 || event.shiftKey) return;
    const pressed = event.target.closest(".text")?.closest(".passage");
    edition = pressed?.dataset.edition ?? null;
    refresh();
  });

  document.addEventListener("copy", (event) => {
    const text = selectedText(page);
    if (text === "") return;
    event.clipboardData.setData("text/plain", text);
    event.preventDefault();
  });

  return { refresh };
}

/** The selected part of each passage, on a line of its own. */
function selectedText(page) {
  const selection = document.getSelection();
  if (selection.rangeCount === 0 || selection.isCollapsed) return "";
  const range = selection.getRangeAt(0);
  const one = page.classList.contains("one-edition") ? ".chosen" : "";
  return [...page.querySelectorAll(`.passage${one}:not(.missing) .text`)]
    .filter((text) => range.intersectsNode(text))
    .map((text) => {
      const part = document.createRange();
      part.selectNodeContents(text);
      if (text.contains(range.startContainer)) {
        part.setStart(range.startContainer, range.startOffset);
      }
      if (text.contains(range.endContainer)) {
        part.setEnd(range.endContainer, range.endOffset);
      }
      return part.toString();
    })
    .filter((text) => text !== "")
    .join("\n");
}
