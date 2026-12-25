// Filters the documentation sections as you type.
document.addEventListener("DOMContentLoaded", () => {
  const input = document.getElementById("search");
  const sections = [...document.querySelectorAll(".doc")];
  const fold = (text) => text.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLowerCase();
  input.addEventListener("input", () => {
    const query = fold(input.value.trim());
    const lang = document.documentElement.lang;
    let found = 0;
    for (const section of sections) {
      const copy = section.cloneNode(true);
      copy.querySelectorAll(lang === "es" ? ".en" : ".es").forEach((node) => node.remove());
      section.hidden = !fold(copy.textContent).includes(query);
      if (!section.hidden) found++;
    }
    document.getElementById("nothing").hidden = found > 0;
  });
});
