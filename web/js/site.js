// Language selection, shared header and footer.
(() => {
  const repo = "https://github.com/IkerPlays/Spark";
  const pages = [
    ["index", "Home", "Inicio"],
    ["download", "Download", "Descargar"],
    ["releases", "Releases", "Releases"],
    ["roadmap", "Roadmap", "Hoja de ruta"],
    ["changelog", "Changelog", "Cambios"],
    ["wiki", "Wiki", "Wiki"],
  ];

  let saved = null;
  try { saved = localStorage.getItem("spark-lang"); } catch { /* storage blocked */ }
  let lang = saved || (navigator.language.toLowerCase().startsWith("es") ? "es" : "en");
  document.documentElement.lang = lang;

  const element = (tag, attributes = {}, ...children) => {
    const node = Object.assign(document.createElement(tag), attributes);
    node.append(...children);
    return node;
  };
  const both = (en, es) => [
    element("span", { className: "en", lang: "en" }, en),
    element("span", { className: "es", lang: "es" }, es),
  ];
  window.spark = { element, both, repo };

  document.addEventListener("DOMContentLoaded", () => {
    const current = document.body.dataset.page;
    const links = pages.map(([id, en, es]) => {
      const link = element("a", { href: id === "index" ? "/" : `/${id}.html` }, ...both(en, es));
      if (id === current) link.setAttribute("aria-current", "page");
      return link;
    });
    links.push(element("a", { href: repo }, "GitHub"));

    const toggle = element("button", { type: "button", className: "lang-toggle" }, ...both("Español", "English"));
    toggle.addEventListener("click", () => {
      lang = lang === "es" ? "en" : "es";
      document.documentElement.lang = lang;
      try { localStorage.setItem("spark-lang", lang); } catch { /* storage blocked */ }
    });

    const brand = element("a", { href: "/", className: "brand" },
      element("img", { src: "/icon.png", alt: "", width: 28, height: 28 }), "Spark");
    document.body.prepend(element("header", {}, brand, element("nav", {}, ...links), toggle));
    document.body.append(element("footer", {}, "Spark · MIT · ", element("a", { href: repo }, "GitHub")));
  });
})();
