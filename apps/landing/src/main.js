import "./demo.jsx";

const menu = document.querySelector(".menu");
const nav = document.querySelector("#nav");
menu.hidden = false;

function setMenu(open) {
  menu.setAttribute("aria-expanded", String(open));
  nav.classList.toggle("open", open);
  if (open) nav.querySelector("a").focus({ preventScroll: true });
}

menu.addEventListener("click", () => setMenu(!nav.classList.contains("open")));
document.addEventListener("click", (event) => {
  if (nav.classList.contains("open") && !menu.contains(event.target)) setMenu(false);
});
nav.addEventListener("focusout", (event) => {
  if (event.relatedTarget && !nav.contains(event.relatedTarget) && event.relatedTarget !== menu) {
    setMenu(false);
  }
});

document.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && nav.classList.contains("open")) {
    setMenu(false);
    menu.focus();
  }
});

const preview = document.querySelector("dialog");
const image = preview.querySelector("img");
if (preview.showModal) {
  for (const link of document.querySelectorAll("a.shot")) {
    link.addEventListener("click", (event) => {
      if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
      event.preventDefault();
      image.src = link.href;
      image.alt = link.querySelector("img").alt;
      preview.showModal();
      preview.querySelector(".preview-scroll").scrollLeft = 0;
    });
  }
  preview.addEventListener("click", (event) => {
    if (event.target !== image) preview.close();
  });
}

if ("IntersectionObserver" in window && !matchMedia("(prefers-reduced-motion: reduce)").matches) {
  const observer = new IntersectionObserver((entries) => {
    for (const entry of entries) {
      if (!entry.isIntersecting) continue;
      entry.target.classList.add("visible");
      observer.unobserve(entry.target);
    }
  });
  for (const element of document.querySelectorAll("[data-reveal]")) observer.observe(element);
}
