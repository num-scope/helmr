// Inlined in both static sites before the page paints. Existing unprefixed URLs
// are the Chinese pages and also the entry points for browser language detection.
(() => {
  const url = new URL(location.href);
  const root = /^\/docs(?:\/|$)/.test(url.pathname) ? "/docs" : "";
  const route = url.pathname.slice(root.length);
  const english = /^\/en(?:\/|$)/.test(route);
  const key = "helmr.language";
  const choice = url.searchParams.get("lang");
  const explicit = choice === "en" || choice === "zh";
  let saved;
  try {
    if (explicit) localStorage.setItem(key, choice);
    saved = localStorage.getItem(key);
  } catch {
    // Private browsing can block storage. The explicit URL still works.
  }

  const preferred = (navigator.languages?.length ? navigator.languages : [navigator.language])
    .map(tag => tag?.toLowerCase().split("-")[0])
    .find(lang => lang === "zh" || lang === "en");
  const fallback = saved === "zh" || saved === "en" ? saved : preferred || "en";
  const lang = explicit ? choice : english ? "en" : fallback;

  if (explicit && saved === choice) url.searchParams.delete("lang");
  const path = (english ? route.slice(3) : route) || "/";
  url.pathname = root + (lang === "en" ? "/en" : "") + path;
  if (root && /\/[^./]+$/.test(url.pathname)) url.pathname += "/";
  if (url.pathname !== location.pathname) {
    location.replace(url);
  } else if (explicit && url.href !== location.href) {
    history.replaceState(history.state, "", url);
  }
})();
