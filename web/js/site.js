// Language selection, shared header and footer.
(() => {
  const repo = "https://github.com/IkerPlays/Spark";
  const L = (id, en, es) => ({ href: `/${id}`, en, es });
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
    const link = ({ href, en, es }) => element("a", { href }, ...both(en, es));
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

    const download = element("a", { href: "/download", className: "button primary" }, ...both("Download", "Descargar"));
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

    router(nav, menu);
  });

  // Every page lives in index.html; this shows the one matching the address.
  function router(nav, menu) {
    const pages = [...document.querySelectorAll(".page")];
    const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
    // Browsers with view transitions cross-fade between pages.
    const transitions = !still && typeof document.startViewTransition === "function";
    document.documentElement.classList.toggle("transitions", transitions);
    const reveal = new IntersectionObserver((entries) => {
      for (const entry of entries) {
        if (!entry.isIntersecting) continue;
        entry.target.classList.add("in");
        reveal.unobserve(entry.target);
      }
    }, { threshold: 0.08 });
    if (!still) {
      for (const node of document.querySelectorAll(".page .card, .split > *, .section h2, .window")) {
        node.classList.add("reveal");
        // Siblings arrive one after another.
        const place = [...node.parentElement.children].indexOf(node);
        node.style.setProperty("--delay", `${(place % 4) * 80}ms`);
        reveal.observe(node);
      }
    }

    const show = () => {
      // Old links ended in .html.
      let path = location.pathname.replace(/(\/index)?\.html$/, "").replace(/(.)\/$/, "$1") || "/";
      if (path !== location.pathname) history.replaceState(null, "", path + location.hash);
      const page = pages.find((p) => p.dataset.route === path) || pages.find((p) => p.dataset.route === "404");
      for (const other of pages) other.hidden = other !== page;
      document.title = page.dataset.title;
      for (const a of document.querySelectorAll("header nav a, footer a")) {
        if (a.getAttribute("href") === path) a.setAttribute("aria-current", "page");
        else a.removeAttribute("aria-current");
      }
      nav.classList.remove("open");
      menu.setAttribute("aria-expanded", "false");
      const target = location.hash && document.getElementById(location.hash.slice(1));
      if (target) target.scrollIntoView({ behavior: "instant" });
      else scrollTo({ top: 0, behavior: "instant" });
    };

    document.addEventListener("click", (event) => {
      const a = event.target.closest("a[href]");
      if (!a || event.defaultPrevented || event.button !== 0 || a.target ||
          event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
      const url = new URL(a.href);
      // In-page anchors keep the browser's own behaviour.
      if (url.origin !== location.origin || (url.pathname === location.pathname && url.hash)) return;
      event.preventDefault();
      if (url.pathname !== location.pathname) history.pushState(null, "", url.pathname + url.hash);
      if (transitions) document.startViewTransition(show);
      else show();
    });
    addEventListener("popstate", show);
    addEventListener("scroll", () => {
      document.querySelector("header").classList.toggle("scrolled", scrollY > 10);
    }, { passive: true });
    show();
  }
})();
