(() => {
  "use strict";

  const MONTHS_ID = [
    "Januari", "Februari", "Maret", "April", "Mei", "Juni",
    "Juli", "Agustus", "September", "Oktober", "November", "Desember"
  ];

  function escapeHtml(str) {
    return String(str ?? "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function formatDateId(iso) {
    if (!iso) return "";
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return String(iso);
    return `${d.getUTCDate()} ${MONTHS_ID[d.getUTCMonth()]} ${d.getUTCFullYear()}`;
  }

  function slugifyText(text) {
    return String(text || "")
      .normalize("NFKD")
      .replace(/[\u0300-\u036f]/g, "")
      .toLowerCase()
      .replace(/[^a-z0-9\s-]/g, " ")
      .trim()
      .split(/\s+/)
      .slice(0, 7)
      .join("-")
      .replace(/-+/g, "-")
      .replace(/^-|-$/g, "");
  }

  function getMemoryUrl(mem) {
    const base = (mem.title && mem.title.trim()) || (mem.location && mem.location.trim()) || (mem.description && mem.description.trim()) || "memori";
    const slug = slugifyText(base) || mem.id;
    return `/memories/${encodeURIComponent(slug)}`;
  }

  function getSessionId() {
    let id = localStorage.getItem("mj_session_id");
    if (!id) {
      id = (crypto && crypto.randomUUID) ? crypto.randomUUID() : `sess-${Date.now()}-${Math.random().toString(16).slice(2)}`;
      localStorage.setItem("mj_session_id", id);
    }
    return id;
  }

  // ─── Toast Helper ──────────────────────────────────────────────────────────
  function showToast(message, type = "info", durationMs = 2800) {
    let root = document.getElementById("toast-root");
    if (!root) {
      root = document.createElement("div");
      root.id = "toast-root";
      root.className = "toast-root";
      document.body.appendChild(root);
    }
    const el = document.createElement("div");
    el.className = `toast-item ${type === "error" ? "is-error" : type === "success" ? "is-success" : ""}`;
    el.textContent = message;
    root.appendChild(el);
    if (durationMs > 0) {
      setTimeout(() => el.remove(), durationMs);
    }
    return el;
  }
  window.LovelogToast = showToast;

  // ─── Navbar Scroll & Mobile Drawer ─────────────────────────────────────────
  function initNavbar() {
    const nav = document.getElementById("site-navbar");
    if (nav) {
      const onScroll = () => nav.classList.toggle("is-scrolled", window.scrollY > 24);
      onScroll();
      window.addEventListener("scroll", onScroll, { passive: true });
    }

    const btn = document.getElementById("mobile-menu-toggle");
    const drawer = document.getElementById("mobile-nav");
    if (btn && drawer) {
      const openIcon = btn.querySelector(".icon-menu-open");
      const closeIcon = btn.querySelector(".icon-menu-close");
      const setOpen = (open) => {
        drawer.classList.toggle("hidden", !open);
        btn.setAttribute("aria-expanded", String(open));
        if (openIcon) openIcon.classList.toggle("hidden", open);
        if (closeIcon) closeIcon.classList.toggle("hidden", !open);
      };
      btn.addEventListener("click", () => setOpen(drawer.classList.contains("hidden")));
      drawer.querySelectorAll("a").forEach((a) => a.addEventListener("click", () => setOpen(false)));
    }
  }

  // ─── Global Persistent Music Player ────────────────────────────────────────
  const TRACKS = [
    { src: "/audio/nadhif-kota-ini.mp3", title: "kota ini tak sama tanpamu", artist: "Nadhif Basalamah" },
    { src: "/audio/Backstreet Boys - Shape Of My Heart (Official HD Video).mp3", title: "Shape Of My Heart", artist: "Backstreet Boys" },
    { src: "/audio/ghea-1000x.mp3", title: "1000X", artist: "Ghea Indrawari" }
  ];

  function encodeAudioPath(src) {
    return src.split("/").map((seg) => encodeURIComponent(seg)).join("/");
  }

  function initMusicPlayer() {
    const hosts = document.querySelectorAll("[data-music-player]");
    if (!hosts.length) return;

    const saved = (() => {
      try { return JSON.parse(sessionStorage.getItem("lovelog_audio_state") || "{}"); }
      catch { return {}; }
    })();

    let currentIndex = Number.isInteger(saved.index) && saved.index >= 0 && saved.index < TRACKS.length ? saved.index : 0;
    let volume = typeof saved.volume === "number" ? Math.min(1, Math.max(0, saved.volume)) : 0.35;
    let isMuted = Boolean(saved.muted);
    let isPlaying = false;
    let userPaused = Boolean(saved.userPaused);
    let hasStartedOnce = false;

    const audio = document.createElement("audio");
    audio.preload = "metadata";
    audio.playsInline = true;
    audio.src = encodeAudioPath(TRACKS[currentIndex].src);
    audio.volume = isMuted ? 0 : volume;
    if (typeof saved.time === "number" && saved.time > 0) {
      audio.addEventListener("loadedmetadata", () => {
        if (saved.time < audio.duration) audio.currentTime = saved.time;
      }, { once: true });
    }
    document.body.appendChild(audio);

    function persistState() {
      try {
        sessionStorage.setItem("lovelog_audio_state", JSON.stringify({
          index: currentIndex,
          volume,
          muted: isMuted,
          userPaused,
          time: audio.currentTime || 0
        }));
      } catch { /* ignore */ }
    }
    window.addEventListener("pagehide", persistState);
    setInterval(persistState, 2500);

    async function attemptPlay() {
      try {
        await audio.play();
        hasStartedOnce = true;
        isPlaying = true;
        renderAll();
        return true;
      } catch {
        isPlaying = false;
        renderAll();
        return false;
      }
    }

    function selectTrack(idx) {
      currentIndex = (idx + TRACKS.length) % TRACKS.length;
      userPaused = false;
      audio.src = encodeAudioPath(TRACKS[currentIndex].src);
      audio.currentTime = 0;
      attemptPlay();
      persistState();
      renderAll();
    }

    function togglePlay() {
      if (audio.paused) {
        userPaused = false;
        attemptPlay();
      } else {
        userPaused = true;
        audio.pause();
        isPlaying = false;
        persistState();
        renderAll();
      }
    }

    audio.addEventListener("play", () => { hasStartedOnce = true; isPlaying = true; renderAll(); });
    audio.addEventListener("pause", () => { isPlaying = false; renderAll(); });
    audio.addEventListener("ended", () => selectTrack(currentIndex + 1));

    const openStates = new WeakMap();

    function renderHost(host) {
      const track = TRACKS[currentIndex];
      const isOpen = Boolean(openStates.get(host));
      const volPct = isMuted ? 0 : Math.round(volume * 100);

      host.innerHTML = `
        <div class="mp-pill">
          <button type="button" class="mp-play-btn ${isPlaying ? "is-playing" : ""}" data-mp-toggle aria-label="${isPlaying ? "Jeda musik" : "Putar musik"}">
            ${isPlaying
              ? `<svg class="icon-xs" viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="4" width="4" height="16"/><rect x="14" y="4" width="4" height="16"/></svg>`
              : `<svg class="icon-xs" viewBox="0 0 24 24" fill="currentColor"><polygon points="6 4 20 12 6 20 6 4"/></svg>`
            }
          </button>
          <button type="button" class="mp-trigger" data-mp-menu aria-expanded="${isOpen}" aria-label="Buka daftar lagu dan pengatur suara">
            ${isPlaying
              ? `<span class="mp-bars" aria-hidden="true"><span></span><span></span><span></span></span>`
              : `<svg class="icon-xs" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/></svg>`
            }
            <span class="mp-track-title">${escapeHtml(track.title)}</span>
          </button>
        </div>
        ${isOpen ? `
          <div class="mp-popover">
            <div class="mp-pop-head">
              <div style="min-width:0;flex:1;">
                <p class="mp-pop-status">${isPlaying ? "Now Playing" : "Paused"}</p>
                <p class="mp-pop-title truncate">${escapeHtml(track.title)}</p>
                <p class="mp-pop-artist truncate">${escapeHtml(track.artist)}</p>
              </div>
              <div class="mp-controls">
                <button type="button" class="mp-ctrl-btn" data-mp-prev aria-label="Lagu sebelumnya">
                  <svg class="icon-xs" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polygon points="19 20 9 12 19 4 19 20"/><line x1="5" y1="19" x2="5" y2="5"/></svg>
                </button>
                <button type="button" class="mp-ctrl-btn mp-ctrl-main" data-mp-toggle aria-label="${isPlaying ? "Jeda" : "Putar"}">
                  ${isPlaying
                    ? `<svg class="icon-sm" viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="4" width="4" height="16"/><rect x="14" y="4" width="4" height="16"/></svg>`
                    : `<svg class="icon-sm" viewBox="0 0 24 24" fill="currentColor"><polygon points="6 4 20 12 6 20 6 4"/></svg>`
                  }
                </button>
                <button type="button" class="mp-ctrl-btn" data-mp-next aria-label="Lagu berikutnya">
                  <svg class="icon-xs" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polygon points="5 4 15 12 5 20 5 4"/><line x1="19" y1="5" x2="19" y2="19"/></svg>
                </button>
              </div>
            </div>
            <div class="mp-list">
              <p class="mp-list-label">Pilih Lagu (${TRACKS.length})</p>
              ${TRACKS.map((t, idx) => `
                <button type="button" class="mp-item ${idx === currentIndex ? "is-active" : ""}" data-mp-select="${idx}">
                  <div style="min-width:0;flex:1;">
                    <div class="truncate">${escapeHtml(t.title)}</div>
                    <p class="mp-item-artist truncate">${escapeHtml(t.artist)}</p>
                  </div>
                  ${idx === currentIndex ? `<svg class="icon-xs" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5"><polyline points="20 6 9 17 4 12"/></svg>` : ""}
                </button>
              `).join("")}
            </div>
            <div class="mp-vol-row">
              <button type="button" data-mp-mute aria-label="${isMuted ? "Aktifkan suara" : "Bisukan suara"}">
                ${isMuted || volume === 0
                  ? `<svg class="icon-sm" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><line x1="23" y1="9" x2="17" y2="15"/><line x1="17" y1="9" x2="23" y2="15"/></svg>`
                  : `<svg class="icon-sm" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"/><path d="M19.07 4.93a10 10 0 0 1 0 14.14"/><path d="M15.54 8.46a5 5 0 0 1 0 7.07"/></svg>`
                }
              </button>
              <input type="range" min="0" max="100" value="${volPct}" class="mp-vol-slider" data-mp-vol aria-label="Volume musik">
              <span class="mp-vol-val">${volPct}%</span>
            </div>
          </div>
        ` : ""}
      `;

      host.querySelectorAll("[data-mp-toggle]").forEach((el) => el.addEventListener("click", (e) => { e.stopPropagation(); togglePlay(); }));
      const menuBtn = host.querySelector("[data-mp-menu]");
      if (menuBtn) menuBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        openStates.set(host, !openStates.get(host));
        renderHost(host);
      });
      const prevBtn = host.querySelector("[data-mp-prev]");
      if (prevBtn) prevBtn.addEventListener("click", (e) => { e.stopPropagation(); selectTrack(currentIndex - 1); });
      const nextBtn = host.querySelector("[data-mp-next]");
      if (nextBtn) nextBtn.addEventListener("click", (e) => { e.stopPropagation(); selectTrack(currentIndex + 1); });
      host.querySelectorAll("[data-mp-select]").forEach((el) => el.addEventListener("click", (e) => {
        e.stopPropagation();
        selectTrack(Number(el.getAttribute("data-mp-select")));
      }));
      const muteBtn = host.querySelector("[data-mp-mute]");
      if (muteBtn) muteBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        isMuted = !isMuted;
        audio.volume = isMuted ? 0 : volume;
        persistState();
        renderAll();
      });
      const volSlider = host.querySelector("[data-mp-vol]");
      if (volSlider) volSlider.addEventListener("input", (e) => {
        isMuted = false;
        volume = Number(e.target.value) / 100;
        audio.volume = volume;
        const valSpan = host.querySelector(".mp-vol-val");
        if (valSpan) valSpan.textContent = `${Math.round(volume * 100)}%`;
        persistState();
      });
    }

    function renderAll() { hosts.forEach(renderHost); }
    renderAll();

    document.addEventListener("click", (e) => {
      hosts.forEach((host) => {
        if (openStates.get(host) && !host.contains(e.target)) {
          openStates.set(host, false);
          renderHost(host);
        }
      });
    });

    if (!userPaused) {
      attemptPlay();
      const unlock = async () => {
        if (userPaused || hasStartedOnce) { cleanup(); return; }
        if (await attemptPlay()) cleanup();
      };
      const cleanup = () => {
        ["pointerdown", "touchstart", "keydown", "click"].forEach((ev) => window.removeEventListener(ev, unlock));
      };
      ["pointerdown", "touchstart", "keydown", "click"].forEach((ev) => window.addEventListener(ev, unlock, { passive: true }));
    }
  }

  // ─── Hero Slider ───────────────────────────────────────────────────────────
  function initHeroSlider() {
    const slider = document.getElementById("hero-slider");
    if (!slider) return;
    const slides = Array.from(slider.querySelectorAll("[data-hero-slide]"));
    const dots = Array.from(slider.querySelectorAll("[data-hero-dot]"));
    if (slides.length <= 1) return;

    let idx = 0;
    let paused = false;

    function go(nextIdx) {
      idx = (nextIdx + slides.length) % slides.length;
      slides.forEach((s, i) => s.classList.toggle("is-active", i === idx));
      dots.forEach((d, i) => {
        const dotEl = d.querySelector(".hero-dot");
        if (dotEl) dotEl.classList.toggle("is-active", i === idx);
        if (i === idx) d.setAttribute("aria-current", "true");
        else d.removeAttribute("aria-current");
      });
    }

    const prevBtn = slider.querySelector("[data-hero-prev]");
    const nextBtn = slider.querySelector("[data-hero-next]");
    if (prevBtn) prevBtn.addEventListener("click", () => go(idx - 1));
    if (nextBtn) nextBtn.addEventListener("click", () => go(idx + 1));
    dots.forEach((d) => d.addEventListener("click", () => go(Number(d.getAttribute("data-hero-dot")))));

    slider.addEventListener("mouseenter", () => { paused = true; });
    slider.addEventListener("mouseleave", () => { paused = false; });
    slider.addEventListener("focusin", () => { paused = true; });
    slider.addEventListener("focusout", () => { paused = false; });

    setInterval(() => { if (!paused) go(idx + 1); }, 5500);
  }

  // ─── Share Widget ──────────────────────────────────────────────────────────
  function mountShareWidget(container, memory, variant = "pill") {
    if (!container || !memory) return;
    const fullUrl = `${window.location.origin}${getMemoryUrl(memory)}`;
    const shareTitle = memory.title ? `${memory.title} — Lovelog Memory Journal` : "Lovelog — Personal Memory Journal";
    const shareText = memory.description
      ? (memory.description.length > 110 ? `${memory.description.slice(0, 110)}...` : memory.description)
      : "Lihat kepingan memori ini di Lovelog.";
    let isOpen = false;
    let copied = false;

    function render() {
      container.innerHTML = `
        <button type="button" class="${variant === "icon" ? "share-icon-btn" : "action-pill"}" data-share-toggle aria-label="Bagikan memori ini" aria-expanded="${isOpen}">
          <svg class="${variant === "icon" ? "icon-xs" : "icon-sm"}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true">
            ${copied
              ? `<polyline points="20 6 9 17 4 12"/>`
              : `<circle cx="18" cy="5" r="3"/><circle cx="6" cy="12" r="3"/><circle cx="18" cy="19" r="3"/><line x1="8.59" y1="13.51" x2="15.42" y2="17.49"/><line x1="15.41" y1="6.51" x2="8.59" y2="10.49"/>`
            }
          </svg>
          ${variant === "icon" ? "" : `<span>${copied ? "Tersalin" : "Share"}</span>`}
        </button>
        ${isOpen ? `
          <div class="share-menu">
            <p class="share-menu-title">Bagikan Memori</p>
            <button type="button" class="share-item" data-share-copy>Salin Tautan (Copy Link)</button>
            <button type="button" class="share-item" data-share-wa>Bagikan ke WhatsApp</button>
            <button type="button" class="share-item" data-share-tg>Bagikan ke Telegram</button>
            <button type="button" class="share-item" data-share-x>Bagikan ke X / Twitter</button>
            ${typeof navigator.share === "function" ? `<button type="button" class="share-item" data-share-native>Aplikasi Lainnya...</button>` : ""}
          </div>
        ` : ""}
      `;

      const toggle = container.querySelector("[data-share-toggle]");
      if (toggle) toggle.addEventListener("click", (e) => { e.stopPropagation(); isOpen = !isOpen; render(); });

      const copyBtn = container.querySelector("[data-share-copy]");
      if (copyBtn) copyBtn.addEventListener("click", async (e) => {
        e.stopPropagation();
        try {
          await navigator.clipboard.writeText(fullUrl);
          copied = true;
          isOpen = false;
          showToast("Tautan memori berhasil disalin!", "success");
          render();
          setTimeout(() => { copied = false; render(); }, 2500);
        } catch {
          showToast("Gagal menyalin tautan.", "error");
        }
      });

      const waBtn = container.querySelector("[data-share-wa]");
      if (waBtn) waBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        window.open(`https://wa.me/?text=${encodeURIComponent(`${shareTitle}\n"${shareText}"\n\n${fullUrl}`)}`, "_blank", "noopener,noreferrer");
        isOpen = false; render();
      });

      const tgBtn = container.querySelector("[data-share-tg]");
      if (tgBtn) tgBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        window.open(`https://t.me/share/url?url=${encodeURIComponent(fullUrl)}&text=${encodeURIComponent(`${shareTitle} — ${shareText}`)}`, "_blank", "noopener,noreferrer");
        isOpen = false; render();
      });

      const xBtn = container.querySelector("[data-share-x]");
      if (xBtn) xBtn.addEventListener("click", (e) => {
        e.stopPropagation();
        window.open(`https://twitter.com/intent/tweet?url=${encodeURIComponent(fullUrl)}&text=${encodeURIComponent(`${shareTitle}\n${shareText}`)}`, "_blank", "noopener,noreferrer");
        isOpen = false; render();
      });

      const nativeBtn = container.querySelector("[data-share-native]");
      if (nativeBtn) nativeBtn.addEventListener("click", async (e) => {
        e.stopPropagation();
        try { await navigator.share({ title: shareTitle, text: shareText, url: fullUrl }); } catch { /* cancelled */ }
        isOpen = false; render();
      });
    }

    render();
    document.addEventListener("click", (e) => {
      if (isOpen && !container.contains(e.target)) { isOpen = false; render(); }
    });
  }

  // ─── Like Button Binder ────────────────────────────────────────────────────
  function bindLikeButton(btn, postId, initialCount, onCountChange) {
    if (!btn) return;
    let count = Number(initialCount) || 0;
    let hasLiked = false;
    const label = btn.querySelector("[data-like-label]");

    function updateUi() {
      btn.classList.toggle("is-liked", hasLiked);
      btn.setAttribute("aria-pressed", String(hasLiked));
      if (label) label.textContent = `${count} ${count === 1 ? "Like" : "Likes"}`;
    }
    updateUi();

    const sessionId = getSessionId();
    fetch(`/api/memories/${encodeURIComponent(postId)}/likes/status?sessionIdentifier=${encodeURIComponent(sessionId)}`)
      .then((r) => r.ok ? r.json() : { hasLiked: false })
      .then((data) => { if (data.hasLiked) { hasLiked = true; updateUi(); } })
      .catch(() => {});

    btn.addEventListener("click", async () => {
      if (hasLiked) {
        hasLiked = false;
        count = Math.max(0, count - 1);
        updateUi();
        if (onCountChange) onCountChange(count);
        await fetch(`/api/memories/${encodeURIComponent(postId)}/likes?sessionIdentifier=${encodeURIComponent(sessionId)}`, { method: "DELETE" }).catch(() => {});
      } else {
        hasLiked = true;
        count += 1;
        updateUi();
        if (onCountChange) onCountChange(count);
        await fetch(`/api/memories/${encodeURIComponent(postId)}/likes`, {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ sessionIdentifier: sessionId })
        }).catch(() => {});
      }
    });
  }

  // ─── Comments Component (Threaded Replies) ─────────────────────────────────
  function mountCommentsWidget(container, postId, onCountUpdate) {
    if (!container) return;
    let comments = [];
    let loading = true;
    let replyToId = null;

    function render() {
      const mainComments = comments.filter((c) => !c.parent_id);
      const getReplies = (pid) => comments.filter((c) => c.parent_id === pid);

      container.innerHTML = `
        <h3 class="comments-title">Reflections (${comments.length})</h3>
        ${loading
          ? `<p class="text-muted">Memuat refleksi...</p>`
          : `<div class="comments-list">
              ${mainComments.length === 0
                ? `<p class="text-muted" style="text-transform:uppercase;letter-spacing:0.18em;font-weight:700;">Be the first to leave a reflection.</p>`
                : mainComments.map((c) => {
                    const replies = getReplies(c.id);
                    return `
                      <div>
                        <div class="comment-head">
                          <div class="comment-meta">
                            <span class="comment-author">${escapeHtml(c.username)}</span>
                            <span>&bull;</span>
                            <span class="comment-date">${escapeHtml(formatDateId(c.created_at))}</span>
                          </div>
                          <button type="button" class="comment-reply-btn" data-reply-toggle="${escapeHtml(c.id)}">
                            ${replyToId === c.id ? "Cancel" : "Reply"}
                          </button>
                        </div>
                        <p class="comment-body">${escapeHtml(c.content)}</p>
                        ${replies.length ? `
                          <div class="comment-replies">
                            ${replies.map((r) => `
                              <div>
                                <div class="comment-meta" style="margin-bottom:0.35rem;">
                                  <span class="comment-author">${escapeHtml(r.username)}</span>
                                  <span>&bull;</span>
                                  <span class="comment-date">${escapeHtml(formatDateId(r.created_at))}</span>
                                </div>
                                <p class="comment-body" style="font-size:1rem;">${escapeHtml(r.content)}</p>
                              </div>
                            `).join("")}
                          </div>
                        ` : ""}
                        ${replyToId === c.id ? `
                          <form class="comment-form" data-reply-form="${escapeHtml(c.id)}" style="margin-top:1rem;padding-left:1.5rem;border-top:none;">
                            <p class="comment-form-title">Replying to ${escapeHtml(c.username)}</p>
                            <input type="text" name="username" placeholder="Your Name / Initial" required maxlength="50" class="comment-input">
                            <textarea name="content" placeholder="Your reply..." required rows="2" class="comment-input"></textarea>
                            <p class="comment-error hidden" data-form-err></p>
                            <button type="submit" class="comment-submit">Post Reply</button>
                          </form>
                        ` : ""}
                      </div>
                    `;
                  }).join("")
              }
            </div>`
        }
        <form class="comment-form" data-main-comment-form>
          <h4 class="comment-form-title">Tulis Refleksi Baru</h4>
          <input type="text" name="username" placeholder="Masukkan nama atau inisial Anda" required maxlength="50" class="comment-input">
          <textarea name="content" placeholder="Tuliskan kesan atau kenangan Anda..." required rows="3" class="comment-input"></textarea>
          <p class="comment-error hidden" data-form-err></p>
          <button type="submit" class="comment-submit">Kirim Refleksi</button>
        </form>
      `;

      container.querySelectorAll("[data-reply-toggle]").forEach((btn) => {
        btn.addEventListener("click", () => {
          const id = btn.getAttribute("data-reply-toggle");
          replyToId = replyToId === id ? null : id;
          render();
        });
      });

      const attachSubmit = (form, parentId) => {
        if (!form) return;
        form.addEventListener("submit", async (e) => {
          e.preventDefault();
          const fd = new FormData(form);
          const username = String(fd.get("username") || "").trim();
          const content = String(fd.get("content") || "").trim();
          if (!username || !content) return;
          const submitBtn = form.querySelector('button[type="submit"]');
          const errEl = form.querySelector("[data-form-err]");
          if (submitBtn) submitBtn.disabled = true;
          if (errEl) errEl.classList.add("hidden");

          try {
            const res = await fetch(`/api/memories/${encodeURIComponent(postId)}/comments`, {
              method: "POST",
              headers: { "Content-Type": "application/json" },
              body: JSON.stringify({ username, content, parentId: parentId || null })
            });
            const body = await res.json();
            if (!res.ok) throw new Error(body.error || "Gagal mengirim komentar.");
            comments.push(body);
            replyToId = null;
            if (onCountUpdate) onCountUpdate(comments.length);
            render();
          } catch (err) {
            if (errEl) { errEl.textContent = err.message; errEl.classList.remove("hidden"); }
            if (submitBtn) submitBtn.disabled = false;
          }
        });
      };

      attachSubmit(container.querySelector("[data-main-comment-form]"), null);
      container.querySelectorAll("[data-reply-form]").forEach((f) => attachSubmit(f, f.getAttribute("data-reply-form")));
    }

    render();
    fetch(`/api/memories/${encodeURIComponent(postId)}/comments`)
      .then((r) => r.ok ? r.json() : [])
      .then((data) => {
        comments = Array.isArray(data) ? data : [];
        loading = false;
        if (onCountUpdate) onCountUpdate(comments.length);
        render();
      })
      .catch(() => { loading = false; render(); });
  }

  // ─── Home Gallery + IG Modal ───────────────────────────────────────────────
  function initHomeGallery() {
    const dataEl = document.getElementById("lovelog-memories-data");
    const container = document.getElementById("gallery-container");
    if (!dataEl || !container) return;

    let memories = [];
    try { memories = JSON.parse(dataEl.textContent || "[]"); } catch { return; }

    let viewMode = "compact";
    let searchQuery = "";
    let visibleCount = 12;
    let selectedId = null;
    let modalImageIndex = 0;
    let modalShowComments = false;

    const searchInput = document.getElementById("gallery-search");
    const searchClear = document.getElementById("gallery-search-clear");
    const compactBtn = document.getElementById("view-compact-btn");
    const editorialBtn = document.getElementById("view-editorial-btn");
    const emptySearch = document.getElementById("gallery-empty-search");
    const loadMoreWrap = document.getElementById("gallery-load-more-wrap");
    const loadMoreBtn = document.getElementById("gallery-load-more-btn");
    const modalRoot = document.getElementById("ig-modal-root");

    function getFiltered() {
      const q = searchQuery.trim().toLowerCase();
      if (!q) return memories;
      return memories.filter((m) =>
        (m.title || "").toLowerCase().includes(q) ||
        (m.description || "").toLowerCase().includes(q) ||
        (m.location || "").toLowerCase().includes(q) ||
        (m.mood || "").toLowerCase().includes(q)
      );
    }

    function renderGrid() {
      const filtered = getFiltered();
      const visible = filtered.slice(0, visibleCount);
      const hasMore = visibleCount < filtered.length;

      if (searchClear) searchClear.classList.toggle("hidden", !searchQuery);
      if (loadMoreWrap) loadMoreWrap.classList.toggle("hidden", !hasMore);

      if (filtered.length === 0) {
        container.classList.add("hidden");
        if (emptySearch) {
          emptySearch.classList.remove("hidden");
          const p = emptySearch.querySelector("p");
          if (p) p.textContent = `Tidak ditemukan memori untuk "${searchQuery}"`;
        }
        return;
      }

      container.classList.remove("hidden");
      if (emptySearch) emptySearch.classList.add("hidden");

      if (viewMode === "compact") {
        container.className = "gallery-compact-grid";
        container.innerHTML = visible.map((m, idx) => {
          const title = m.title || m.description;
          const totalPhotos = (m.post_images ? m.post_images.length : 0) + 1;
          return `
            <button type="button" class="compact-tile" data-open-memory="${escapeHtml(m.id)}">
              <img src="${escapeHtml(m.cover_image_url)}" alt="${escapeHtml(title)}" class="compact-tile-img" loading="${idx < 3 ? "eager" : "lazy"}">
              <div class="compact-tile-overlay"></div>
              <div class="compact-tile-caption">
                <h3 class="compact-tile-title">${escapeHtml(title)}</h3>
                <div class="compact-tile-date"><span>${escapeHtml(formatDateId(m.memory_date))}</span></div>
              </div>
              ${totalPhotos > 1 ? `<div class="photo-count-badge"><span>${totalPhotos}</span></div>` : ""}
            </button>
          `;
        }).join("");
      } else {
        container.className = "gallery-editorial-grid";
        container.innerHTML = visible.map((m, idx) => {
          const likes = m.likes && m.likes[0] ? m.likes[0].count : 0;
          const commentsCount = m.comments && m.comments[0] ? m.comments[0].count : 0;
          const totalPhotos = (m.post_images ? m.post_images.length : 0) + 1;
          return `
            <article class="editorial-card">
              <button type="button" class="editorial-cover-btn" data-open-memory="${escapeHtml(m.id)}">
                <img src="${escapeHtml(m.cover_image_url)}" alt="${escapeHtml(m.title || m.description)}" class="editorial-cover-img" loading="${idx < 3 ? "eager" : "lazy"}">
                ${totalPhotos > 1 ? `<span class="photo-count-badge">${totalPhotos}</span>` : ""}
              </button>
              <div class="editorial-body">
                <div>
                  <div class="editorial-meta">
                    <span>${escapeHtml(formatDateId(m.memory_date))}</span>
                    ${m.location ? `<span>&bull;</span><span class="truncate">${escapeHtml(m.location)}</span>` : ""}
                  </div>
                  <button type="button" data-open-memory="${escapeHtml(m.id)}">
                    <h3 class="editorial-title">${escapeHtml(m.title || "Sepotong Kenangan")}</h3>
                  </button>
                  <p class="editorial-desc">${escapeHtml(m.description)}</p>
                </div>
                <div class="editorial-foot">
                  <div class="editorial-stats">
                    <span class="editorial-stat">&hearts; ${likes}</span>
                    <span class="editorial-stat">&#128172; ${commentsCount}</span>
                  </div>
                  <div class="share-wrap" data-card-share="${escapeHtml(m.id)}"></div>
                </div>
              </div>
            </article>
          `;
        }).join("");

        container.querySelectorAll("[data-card-share]").forEach((el) => {
          const mid = el.getAttribute("data-card-share");
          const mem = visible.find((x) => x.id === mid);
          if (mem) mountShareWidget(el, mem, "icon");
        });
      }

      container.querySelectorAll("[data-open-memory]").forEach((el) => {
        el.addEventListener("click", () => {
          selectedId = el.getAttribute("data-open-memory");
          modalImageIndex = 0;
          modalShowComments = false;
          renderModal();
        });
      });
    }

    function renderModal() {
      if (!modalRoot) return;
      const filtered = getFiltered();
      const memIdx = selectedId ? filtered.findIndex((m) => m.id === selectedId) : -1;
      if (memIdx < 0) {
        modalRoot.innerHTML = "";
        document.body.style.overflow = "";
        return;
      }

      document.body.style.overflow = "hidden";
      const mem = filtered[memIdx];
      const images = [mem.cover_image_url, ...(mem.post_images || []).map((i) => i.image_url)];
      const hasPrevMem = memIdx > 0;
      const hasNextMem = memIdx < filtered.length - 1;
      const likeCount = mem.likes && mem.likes[0] ? mem.likes[0].count : 0;
      const commentCount = mem.comments && mem.comments[0] ? mem.comments[0].count : 0;

      modalRoot.innerHTML = `
        <div class="modal-backdrop" role="dialog" aria-modal="true" aria-label="${escapeHtml(mem.title || "Detail Memori")}">
          <button type="button" class="modal-close-btn" data-ig-close aria-label="Tutup modal">
            <svg class="icon-md" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>
          </button>
          ${hasPrevMem ? `<button type="button" class="modal-nav-btn modal-nav-prev" data-ig-prev-mem aria-label="Memori sebelumnya"><svg class="icon-lg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polyline points="15 18 9 12 15 6"/></svg></button>` : ""}
          ${hasNextMem ? `<button type="button" class="modal-nav-btn modal-nav-next" data-ig-next-mem aria-label="Memori berikutnya"><svg class="icon-lg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polyline points="9 18 15 12 9 6"/></svg></button>` : ""}

          <div class="ig-modal-shell">
            <div class="ig-modal-media">
              <img src="${escapeHtml(images[modalImageIndex])}" alt="${escapeHtml(mem.title || mem.description)}" class="ig-modal-img">
              ${images.length > 1 ? `<div class="ig-img-counter">${modalImageIndex + 1} / ${images.length}</div>` : ""}
              ${modalImageIndex > 0 ? `<button type="button" class="ig-img-arrow ig-img-prev" data-ig-prev-img aria-label="Foto sebelumnya"><svg class="icon-md" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polyline points="15 18 9 12 15 6"/></svg></button>` : ""}
              ${modalImageIndex < images.length - 1 ? `<button type="button" class="ig-img-arrow ig-img-next" data-ig-next-img aria-label="Foto berikutnya"><svg class="icon-md" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polyline points="9 18 15 12 9 6"/></svg></button>` : ""}
            </div>

            <div class="ig-modal-panel">
              <div class="ig-panel-head">
                <div class="ig-panel-badge-row">
                  <div class="ig-panel-meta">
                    <span class="ig-num-badge">No. ${String(memIdx + 1).padStart(2, "0")}</span>
                    <span>&bull;</span>
                    <span>${escapeHtml(formatDateId(mem.memory_date))}</span>
                  </div>
                </div>
                ${mem.title ? `<h2 class="ig-panel-title">${escapeHtml(mem.title)}</h2>` : ""}
                ${mem.location ? `<div class="ig-panel-loc"><span>${escapeHtml(mem.location)}</span></div>` : ""}
              </div>

              <div class="ig-panel-scroll">
                <p class="ig-panel-desc">${escapeHtml(mem.description)}</p>
                <div class="ig-panel-divider"></div>
                <button type="button" class="ig-reflections-toggle" data-ig-toggle-comments aria-expanded="${modalShowComments}">
                  <span data-ig-comment-label>${commentCount} Reflections</span>
                  <span>${modalShowComments ? "▾" : "▸"}</span>
                </button>
                <div id="ig-comments-slot" class="${modalShowComments ? "" : "hidden"}" style="padding-top:0.75rem;"></div>
              </div>

              <div class="ig-panel-foot">
                <button type="button" class="action-pill" data-ig-like aria-pressed="false">
                  <svg class="icon-sm heart-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M20.84 4.61a5.5 5.5 0 0 0-7.78 0L12 5.67l-1.06-1.06a5.5 5.5 0 0 0-7.78 7.78l1.06 1.06L12 21.23l7.78-7.78 1.06-1.06a5.5 5.5 0 0 0 0-7.78z"/></svg>
                  <span data-like-label>${likeCount} ${likeCount === 1 ? "Like" : "Likes"}</span>
                </button>
                <div class="share-wrap" data-ig-share></div>
                <a href="${escapeHtml(getMemoryUrl(mem))}" class="ig-open-story-btn">Buka Cerita</a>
              </div>
            </div>
          </div>
        </div>
      `;

      modalRoot.querySelector("[data-ig-close]")?.addEventListener("click", () => { selectedId = null; renderModal(); });
      modalRoot.querySelector("[data-ig-prev-mem]")?.addEventListener("click", () => { selectedId = filtered[memIdx - 1].id; modalImageIndex = 0; modalShowComments = false; renderModal(); });
      modalRoot.querySelector("[data-ig-next-mem]")?.addEventListener("click", () => { selectedId = filtered[memIdx + 1].id; modalImageIndex = 0; modalShowComments = false; renderModal(); });
      modalRoot.querySelector("[data-ig-prev-img]")?.addEventListener("click", () => { modalImageIndex = Math.max(0, modalImageIndex - 1); renderModal(); });
      modalRoot.querySelector("[data-ig-next-img]")?.addEventListener("click", () => { modalImageIndex = Math.min(images.length - 1, modalImageIndex + 1); renderModal(); });

      const likeBtn = modalRoot.querySelector("[data-ig-like]");
      bindLikeButton(likeBtn, mem.id, likeCount, (newCount) => {
        mem.likes = [{ count: newCount }];
      });
      mountShareWidget(modalRoot.querySelector("[data-ig-share]"), mem, "pill");

      const commentsSlot = modalRoot.querySelector("#ig-comments-slot");
      const commentLabel = modalRoot.querySelector("[data-ig-comment-label]");
      if (modalShowComments && commentsSlot) {
        mountCommentsWidget(commentsSlot, mem.id, (n) => {
          mem.comments = [{ count: n }];
          if (commentLabel) commentLabel.textContent = `${n} Reflections`;
        });
      }
      modalRoot.querySelector("[data-ig-toggle-comments]")?.addEventListener("click", () => {
        modalShowComments = !modalShowComments;
        renderModal();
      });
    }

    window.addEventListener("keydown", (e) => {
      if (!selectedId) return;
      const filtered = getFiltered();
      const memIdx = filtered.findIndex((m) => m.id === selectedId);
      if (memIdx < 0) return;
      const mem = filtered[memIdx];
      const totalImgs = 1 + (mem.post_images ? mem.post_images.length : 0);

      if (e.key === "Escape") { selectedId = null; renderModal(); }
      else if (e.key === "ArrowLeft") {
        if (modalImageIndex > 0) { modalImageIndex -= 1; renderModal(); }
        else if (memIdx > 0) { selectedId = filtered[memIdx - 1].id; modalImageIndex = 0; modalShowComments = false; renderModal(); }
      } else if (e.key === "ArrowRight") {
        if (modalImageIndex < totalImgs - 1) { modalImageIndex += 1; renderModal(); }
        else if (memIdx < filtered.length - 1) { selectedId = filtered[memIdx + 1].id; modalImageIndex = 0; modalShowComments = false; renderModal(); }
      }
    });

    if (searchInput) {
      searchInput.addEventListener("input", () => { searchQuery = searchInput.value; visibleCount = 12; renderGrid(); });
    }
    if (searchClear) {
      searchClear.addEventListener("click", () => { searchQuery = ""; if (searchInput) searchInput.value = ""; renderGrid(); });
    }
    if (compactBtn) {
      compactBtn.addEventListener("click", () => {
        viewMode = "compact";
        compactBtn.classList.add("is-active");
        editorialBtn?.classList.remove("is-active");
        renderGrid();
      });
    }
    if (editorialBtn) {
      editorialBtn.addEventListener("click", () => {
        viewMode = "editorial";
        editorialBtn.classList.add("is-active");
        compactBtn?.classList.remove("is-active");
        renderGrid();
      });
    }
    if (loadMoreBtn) {
      loadMoreBtn.addEventListener("click", () => { visibleCount += 12; renderGrid(); });
    }

    // Bind initial SSR compact tiles before any re-render
    container.querySelectorAll("[data-open-memory]").forEach((el) => {
      el.addEventListener("click", () => {
        selectedId = el.getAttribute("data-open-memory");
        modalImageIndex = 0;
        modalShowComments = false;
        renderModal();
      });
    });
  }

  // ─── Memory Detail Page ────────────────────────────────────────────────────
  function initMemoryDetail() {
    const imgDataEl = document.getElementById("detail-images-data");
    const memDataEl = document.getElementById("detail-memory-data");
    if (!memDataEl) return;

    let memory = null;
    let images = [];
    try { memory = JSON.parse(memDataEl.textContent || "null"); } catch { return; }
    try { images = JSON.parse(imgDataEl?.textContent || "[]"); } catch { images = []; }
    if (!memory) return;

    // Gallery Carousel
    const mainImg = document.getElementById("detail-main-img");
    const blurImg = document.getElementById("detail-blur-img");
    const dots = Array.from(document.querySelectorAll("[data-detail-dot]"));
    const stage = document.getElementById("detail-gallery");
    if (images.length > 1 && mainImg) {
      let idx = 0;
      const setSlide = (nextIdx) => {
        idx = (nextIdx + images.length) % images.length;
        mainImg.src = images[idx];
        if (blurImg) blurImg.src = images[idx];
        dots.forEach((d, i) => d.classList.toggle("is-active", i === idx));
      };
      stage?.querySelector("[data-detail-prev]")?.addEventListener("click", () => setSlide(idx - 1));
      stage?.querySelector("[data-detail-next]")?.addEventListener("click", () => setSlide(idx + 1));
      dots.forEach((d) => d.addEventListener("click", () => setSlide(Number(d.getAttribute("data-detail-dot")))));

      let touchStartX = null;
      stage?.addEventListener("touchstart", (e) => { touchStartX = e.touches[0].clientX; }, { passive: true });
      stage?.addEventListener("touchend", (e) => {
        if (touchStartX === null) return;
        const dx = e.changedTouches[0].clientX - touchStartX;
        if (dx < -45) setSlide(idx + 1);
        else if (dx > 45) setSlide(idx - 1);
        touchStartX = null;
      }, { passive: true });
    }

    // Like Button
    const likeBtn = document.querySelector("[data-like-button]");
    if (likeBtn) {
      bindLikeButton(likeBtn, memory.id, likeBtn.getAttribute("data-initial-count"));
    }

    // Share Widget
    const shareWrap = document.querySelector("[data-share-widget]");
    if (shareWrap) mountShareWidget(shareWrap, memory, "pill");

    // Comments Modal Button
    const commentModalBtn = document.querySelector("[data-open-comments-modal]");
    const commentModalRoot = document.getElementById("comments-modal-root");
    if (commentModalBtn && commentModalRoot) {
      const countLabel = commentModalBtn.querySelector("[data-comment-count-label]");
      commentModalBtn.addEventListener("click", () => {
        document.body.style.overflow = "hidden";
        commentModalRoot.innerHTML = `
          <div class="modal-backdrop modal-backdrop-soft" role="dialog" aria-modal="true" aria-label="Refleksi dan Komentar">
            <div class="comments-dialog">
              <button type="button" class="comments-close" data-close-cm aria-label="Tutup jendela refleksi">
                <svg class="icon-md" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>
              </button>
              <div id="detail-comments-mount"></div>
            </div>
          </div>
        `;
        const backdrop = commentModalRoot.querySelector(".modal-backdrop");
        const dialog = commentModalRoot.querySelector(".comments-dialog");
        const close = () => { commentModalRoot.innerHTML = ""; document.body.style.overflow = ""; };
        backdrop?.addEventListener("click", close);
        dialog?.addEventListener("click", (e) => e.stopPropagation());
        commentModalRoot.querySelector("[data-close-cm]")?.addEventListener("click", close);

        mountCommentsWidget(document.getElementById("detail-comments-mount"), memory.id, (n) => {
          if (countLabel) countLabel.textContent = `${n} Reflections`;
        });
      });
    }
  }

  document.addEventListener("DOMContentLoaded", () => {
    initNavbar();
    initMusicPlayer();
    initHeroSlider();
    initHomeGallery();
    initMemoryDetail();
  });
})();
