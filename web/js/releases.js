// Fills the download and releases pages from the GitHub releases API.
document.addEventListener("DOMContentLoaded", async () => {
  const { element, both, repo } = window.spark;
  const status = document.getElementById("status");
  const say = (en, es) => status.replaceChildren(...both(en, es));
  const isDownload = (url) => url.startsWith(`${repo}/releases/`);

  let releases;
  try {
    const response = await fetch("https://api.github.com/repos/IkerPlays/Spark/releases?per_page=30");
    if (!response.ok) throw new Error(response.status);
    releases = (await response.json()).filter((r) => !r.draft);
  } catch {
    say("Could not reach GitHub. Use the links to the releases page.",
        "No se pudo conectar con GitHub. Usa los enlaces a la página de releases.");
    return;
  }

  const list = document.getElementById("releases");
  if (!list) {
    const stable = releases.find((r) => !r.prerelease);
    if (!stable) {
      say("There is no stable version yet.", "Todavía no hay ninguna versión estable.");
      return;
    }
    say(`Latest stable version: ${stable.name}`, `Última versión estable: ${stable.name}`);
    for (const link of document.querySelectorAll("[data-asset]")) {
      const asset = stable.assets.find((a) => a.name === link.dataset.asset);
      if (asset && isDownload(asset.browser_download_url)) link.href = asset.browser_download_url;
    }
    return;
  }

  if (!releases.length) {
    say("No releases yet.", "Todavía no hay releases.");
    return;
  }
  status.hidden = true;
  for (const release of releases) {
    const date = new Date(release.published_at).toISOString().slice(0, 10);
    const badge = release.prerelease
      ? element("p", { className: "badge next" }, "Devbuild")
      : element("p", { className: "badge done" }, ...both("Stable", "Estable"));
    const files = release.assets
      .filter((a) => isDownload(a.browser_download_url) && a.name.startsWith("Spark-"))
      .map((a) => element("li", {}, element("a", { href: a.browser_download_url }, a.name)));
    list.append(element("article", { className: "card" },
      badge,
      element("h2", {}, release.name || release.tag_name),
      element("p", { className: "muted" }, date),
      element("ul", {}, ...files)));
  }
});
