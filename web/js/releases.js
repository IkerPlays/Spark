// OS-aware download button, plus download links and release list from GitHub.
document.addEventListener("DOMContentLoaded", async () => {
  const { element, both, repo } = window.spark;
  const ua = navigator.userAgent;
  // iPadOS reports itself as a Mac but has a touch screen.
  const os = /android/i.test(ua) ? "android"
    : /iphone|ipad|ipod/i.test(ua) || (/macintosh/i.test(ua) && navigator.maxTouchPoints > 1) ? "ios"
    : /windows/i.test(ua) ? "windows"
    : /mac os/i.test(ua) ? "macos"
    : /linux/i.test(ua) ? "linux" : null;
  const names = { windows: "Windows", macos: "macOS", linux: "Linux", android: "Android", ios: "iOS" };

  const mains = [...document.querySelectorAll("[data-os-download]")];
  if (os) {
    for (const main of mains) {
      main.replaceChildren(...both(`Download for ${names[os]}`, `Descargar para ${names[os]}`));
    }
    document.querySelector(`[data-os="${os}"]`)?.classList.add("current");
  }

  const statuses = [document.getElementById("download-status"), document.getElementById("releases-status")];
  const say = (en, es) => statuses.forEach((status) => status.replaceChildren(...both(en, es)));
  const isDownload = (url) => url.startsWith(`${repo}/releases/`);

  let releases;
  try {
    const response = await fetch("https://api.github.com/repos/IkerPlays/Spark/releases?per_page=30");
    if (!response.ok) throw new Error(response.status);
    releases = (await response.json()).filter((r) => !r.draft);
  } catch {
    say("Could not reach GitHub. The buttons open the releases page.",
        "No se pudo conectar con GitHub. Los botones abren la página de releases.");
    return;
  }

  const list = document.getElementById("releases");
  const stable = releases.find((r) => !r.prerelease);
  if (stable) {
    const url = (name) => stable.assets.find(
      (a) => a.name === name && isDownload(a.browser_download_url))?.browser_download_url;
    for (const link of document.querySelectorAll("[data-asset]")) {
      // Names are listed by preference: older releases lack the installers.
      link.href = link.dataset.asset.split(" ").map(url).find(Boolean) || link.href;
    }
    const mine = document.querySelector(`[data-os="${os}"] [data-asset]`);
    if (mine) mains.filter((m) => m.hasAttribute("data-direct")).forEach((m) => (m.href = mine.href));
  }
  const [downloadStatus, releasesStatus] = statuses;
  downloadStatus.replaceChildren(...(stable
    ? both(`Latest stable version: ${stable.name}`, `Última versión estable: ${stable.name}`)
    : both("The first stable version is not out yet.", "La primera versión estable aún no ha salido.")));

  if (!releases.length) {
    releasesStatus.replaceChildren(...both("No releases yet.", "Todavía no hay releases."));
    return;
  }
  releasesStatus.hidden = true;
  for (const release of releases) {
    const date = new Date(release.published_at).toISOString().slice(0, 10);
    const badge = release.prerelease
      ? element("p", { className: "badge next" }, "Devbuild")
      : element("p", { className: "badge done" }, ...both("Stable", "Estable"));
    const files = release.assets
      .filter((a) => isDownload(a.browser_download_url) && a.name.startsWith("Spark-"))
      .map((a) => element("li", {}, element("a", { href: a.browser_download_url }, a.name)));
    const card = element("article", { className: "card" },
      badge,
      element("h2", {}, release.name || release.tag_name),
      element("p", { className: "muted" }, date),
      element("ul", {}, ...files));
    card.dataset.kind = release.prerelease ? "devbuild" : "stable";
    list.append(card);
  }

  const filters = document.querySelectorAll("[data-filter]");
  for (const button of filters) {
    button.addEventListener("click", () => {
      for (const other of filters) other.setAttribute("aria-pressed", String(other === button));
      for (const card of list.children) {
        card.hidden = button.dataset.filter !== "all" && card.dataset.kind !== button.dataset.filter;
      }
    });
  }
});
