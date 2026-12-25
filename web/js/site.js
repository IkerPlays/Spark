// Language selection, shared header and footer.
(() => {
  const repo = "https://github.com/IkerPlays/Spark";
  const L = (id, en, es) => ({ href: `/${id}.html`, id, en, es });
  const main = [
    L("features", "Features", "Características"),
    L("news", "News", "Noticias"),
    L("community", "Community", "Comunidad"),
    L("wiki", "Docs", "Documentación"),
    L("roadmap", "Roadmap", "Hoja de ruta"),
  ];
  const columns = [
    ["Project", "Proyecto", [L("features", "Features", "Características"), L("roadmap", "Roadmap", "Hoja de ruta"), L("changelog", "Changelog", "Cambios")]],
    ["Get Spark", "Consigue Spark", [L("download", "Download", "Descargar"), L("releases", "Releases", "Releases")]],
    ["Learn", "Aprende", [L("wiki", "Docs", "Documentación"), L("news", "News", "Noticias")]],
    ["Community", "Comunidad", [L("community", "Contribute", "Contribuir"), { href: repo, en: "GitHub", es: "GitHub" }, { href: `${repo}/issues`, en: "Issues", es: "Issues" }]],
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
    const link = ({ href, id, en, es }) => {
      const a = element("a", { href }, ...both(en, es));
      if (id === current) a.setAttribute("aria-current", "page");
      return a;
    };
    const brand = () => element("a", { href: "/", className: "brand" },
      element("img", { src: "/icon.png", alt: "", width: 34, height: 34 }), "Spark");

    const language = element("button", { type: "button", className: "lang-toggle" }, ...both("ES", "EN"));
    language.title = "English / Español";
    language.addEventListener("click", () => {
      lang = lang === "es" ? "en" : "es";
      document.documentElement.lang = lang;
      try { localStorage.setItem("spark-lang", lang); } catch { /* storage blocked */ }
    });

    const nav = element("nav", { id: "menu" }, ...main.map(link), element("a", { href: repo }, "GitHub"));
    const menu = element("button", { type: "button", className: "menu-toggle" }, "☰");
    menu.setAttribute("aria-label", "Menu");
    menu.setAttribute("aria-controls", "menu");
    menu.setAttribute("aria-expanded", "false");
    menu.addEventListener("click", () => {
      menu.setAttribute("aria-expanded", String(nav.classList.toggle("open")));
    });

    const download = element("a", { href: "/download.html", className: "button primary" }, ...both("Download", "Descargar"));
    document.body.prepend(element("header", {},
      element("div", { className: "wrap" }, brand(), nav, language, download, menu)));

    const footerColumns = columns.map(([en, es, items]) =>
      element("div", {}, element("h4", {}, ...both(en, es)), ...items.map(link)));
    document.body.append(element("footer", {},
      element("div", { className: "wrap" },
        element("div", {}, brand(), element("p", {}, ...both(
          "Free and open source game engine. MIT license.",
          "Motor de juegos libre y open source. Licencia MIT."))),
        ...footerColumns)));
  });
})();
