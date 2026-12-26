// Plays a lesson's clip in its page. Without this script the link opens YouTube.
document.querySelectorAll("a.play[data-youtube]").forEach(function (a) {
  a.addEventListener("click", function (e) {
    if (e.metaKey || e.ctrlKey || e.shiftKey) return;
    e.preventDefault();
    var box = document.createElement("div");
    box.className = "play";
    var f = document.createElement("iframe");
    f.src = "https://www.youtube-nocookie.com/embed/" + a.getAttribute("data-youtube") + "?autoplay=1&playsinline=1&rel=0&hl=th";
    f.title = a.getAttribute("data-title");
    f.allow = "autoplay; encrypted-media; picture-in-picture; fullscreen";
    f.allowFullscreen = true;
    // YouTube refuses to play (error 153) when the page doesn't say where it is.
    f.referrerPolicy = "strict-origin-when-cross-origin";
    box.appendChild(f);
    a.replaceWith(box);
    f.focus();
  });
});
