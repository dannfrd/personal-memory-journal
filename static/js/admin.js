(() => {
  "use strict";

  const MAX_CLIENT_FILE_BYTES = 25 * 1024 * 1024;
  const MAX_IMAGE_DIMENSION = 2000;
  const MAX_CROP_DIMENSION = 2400;
  const WEBP_QUALITY = 0.85;

  function toast(msg, type = "info", duration = 2800) {
    if (window.LovelogToast) return window.LovelogToast(msg, type, duration);
    if (type === "error") alert(msg);
    return null;
  }

  // ─── Admin Login (Cloudflare Turnstile + PBKDF2/HMAC Cookie) ───────────────
  function initAdminLogin() {
    const form = document.getElementById("admin-login-form");
    if (!form) return;

    const siteKey = form.getAttribute("data-sitekey") || "1x00000000000000000000AA";
    const errBox = document.getElementById("login-error");
    const submitBtn = document.getElementById("login-submit-btn");
    const submitText = document.getElementById("login-submit-text");
    const tsContainer = document.getElementById("turnstile-container");
    const tsStatus = document.getElementById("turnstile-status");
    const pwInput = document.getElementById("password");
    const pwToggle = document.getElementById("toggle-password");

    let turnstileToken = null;
    let widgetId = null;

    if (pwToggle && pwInput) {
      pwToggle.addEventListener("click", () => {
        const show = pwInput.type === "password";
        pwInput.type = show ? "text" : "password";
        pwToggle.querySelector(".eye-open")?.classList.toggle("hidden", show);
        pwToggle.querySelector(".eye-closed")?.classList.toggle("hidden", !show);
      });
    }

    function setError(msg) {
      if (!errBox) return;
      if (!msg) { errBox.classList.add("hidden"); errBox.textContent = ""; }
      else { errBox.textContent = msg; errBox.classList.remove("hidden"); }
    }

    function setStatus(html) {
      if (!tsStatus) return;
      if (!html) { tsStatus.classList.add("hidden"); tsStatus.innerHTML = ""; }
      else { tsStatus.innerHTML = html; tsStatus.classList.remove("hidden"); }
    }

    function renderTurnstile() {
      if (!tsContainer || !window.turnstile) return;
      if (widgetId) {
        try { window.turnstile.remove(widgetId); } catch { /* ignore */ }
        widgetId = null;
      }
      turnstileToken = null;
      if (submitBtn) submitBtn.disabled = true;

      widgetId = window.turnstile.render(tsContainer, {
        sitekey: siteKey,
        theme: "light",
        size: "normal",
        callback: (token) => {
          turnstileToken = token;
          if (submitBtn) submitBtn.disabled = false;
          setError(null);
          setStatus(null);
        },
        "error-callback": (code) => {
          turnstileToken = null;
          if (submitBtn) submitBtn.disabled = true;
          setStatus(`Gagal memuat verifikasi Cloudflare (Error: ${code || "unknown"}). <button type="button" id="ts-retry-btn" style="text-decoration:underline;font-weight:600;">Coba lagi</button>`);
          document.getElementById("ts-retry-btn")?.addEventListener("click", resetTurnstile);
        },
        "expired-callback": () => {
          turnstileToken = null;
          if (submitBtn) submitBtn.disabled = true;
          setStatus(`Verifikasi kedaluwarsa. <button type="button" id="ts-retry-btn" style="text-decoration:underline;font-weight:600;">Refresh</button>`);
          document.getElementById("ts-retry-btn")?.addEventListener("click", resetTurnstile);
        }
      });
    }

    function resetTurnstile() {
      turnstileToken = null;
      if (submitBtn) submitBtn.disabled = true;
      setStatus(null);
      if (widgetId && window.turnstile) {
        try { window.turnstile.reset(widgetId); return; } catch { /* fallback */ }
      }
      renderTurnstile();
    }

    if (window.turnstile) {
      renderTurnstile();
    } else {
      const script = document.createElement("script");
      script.src = "https://challenges.cloudflare.com/turnstile/v0/api.js?render=explicit";
      script.async = true;
      script.defer = true;
      script.onload = renderTurnstile;
      script.onerror = () => setStatus("Gagal memuat script Cloudflare Turnstile.");
      document.head.appendChild(script);
    }

    form.addEventListener("submit", async (e) => {
      e.preventDefault();
      setError(null);
      if (!turnstileToken) {
        setError("Silakan selesaikan verifikasi keamanan Cloudflare terlebih dahulu.");
        return;
      }

      if (submitBtn) submitBtn.disabled = true;
      if (submitText) submitText.textContent = "Memverifikasi...";

      const fd = new FormData(form);
      const email = String(fd.get("email") || "").trim();
      const password = String(fd.get("password") || "");

      try {
        const res = await fetch("/api/auth/login", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ email, password, turnstileToken })
        });
        const data = await res.json();
        if (!res.ok || !data.success) {
          setError(data.error || "Gagal masuk. Periksa kembali email dan password.");
          if (submitText) submitText.textContent = "Masuk ke Dashboard";
          resetTurnstile();
          return;
        }
        window.location.href = "/admin/posts";
      } catch {
        setError("Terjadi kesalahan pada sistem. Silakan coba beberapa saat lagi.");
        if (submitText) submitText.textContent = "Masuk ke Dashboard";
        resetTurnstile();
      }
    });
  }

  // ─── Admin Sign Out & Row Deletes ──────────────────────────────────────────
  function initAdminActions() {
    const signOutBtn = document.getElementById("admin-signout-btn");
    if (signOutBtn) {
      signOutBtn.addEventListener("click", async () => {
        signOutBtn.disabled = true;
        await fetch("/api/auth/logout", { method: "POST" }).catch(() => {});
        window.location.href = "/admin/login";
      });
    }

    document.querySelectorAll("[data-delete-memory]").forEach((btn) => {
      btn.addEventListener("click", async () => {
        if (!confirm("Are you sure you want to delete this memory? This action cannot be undone.")) return;
        const id = btn.getAttribute("data-delete-memory");
        btn.disabled = true;
        try {
          const res = await fetch(`/api/memories/${encodeURIComponent(id)}`, { method: "DELETE" });
          if (!res.ok) throw new Error("Gagal menghapus memori");
          toast("Memori berhasil dihapus.", "success");
          document.querySelector(`[data-memory-row="${CSS.escape(id)}"]`)?.remove();
        } catch (err) {
          toast(err.message, "error");
          btn.disabled = false;
        }
      });
    });

    document.querySelectorAll("[data-delete-comment]").forEach((btn) => {
      btn.addEventListener("click", async () => {
        if (!confirm("Hapus komentar ini? Tindakan ini tidak bisa dibatalkan.")) return;
        const id = btn.getAttribute("data-delete-comment");
        btn.disabled = true;
        try {
          const res = await fetch(`/api/comments/${encodeURIComponent(id)}`, { method: "DELETE" });
          if (!res.ok) throw new Error("Gagal menghapus komentar");
          toast("Komentar berhasil dihapus.", "success");
          document.querySelector(`[data-comment-row="${CSS.escape(id)}"]`)?.remove();
        } catch (err) {
          toast(err.message, "error");
          btn.disabled = false;
        }
      });
    });
  }

  // ─── Image Helpers & Interactive 16:9 Canvas Cropper ───────────────────────
  function loadImageFromFile(file) {
    return new Promise((resolve, reject) => {
      const url = URL.createObjectURL(file);
      const img = new Image();
      img.onload = () => { URL.revokeObjectURL(url); resolve(img); };
      img.onerror = () => { URL.revokeObjectURL(url); reject(new Error("Gagal memuat gambar.")); };
      img.src = url;
    });
  }

  async function optimizeImageFile(file) {
    if (file.type === "image/gif") return file;
    const img = await loadImageFromFile(file);
    const scale = Math.min(1, MAX_IMAGE_DIMENSION / Math.max(img.width, img.height));
    const isModern = file.type === "image/webp" || file.type === "image/avif";
    if (isModern && scale >= 1 && file.size <= 1.5 * 1024 * 1024) return file;

    const canvas = document.createElement("canvas");
    canvas.width = Math.max(1, Math.round(img.width * scale));
    canvas.height = Math.max(1, Math.round(img.height * scale));
    const ctx = canvas.getContext("2d");
    if (!ctx) return file;
    ctx.drawImage(img, 0, 0, canvas.width, canvas.height);

    const blob = await new Promise((resolve) => canvas.toBlob(resolve, "image/webp", 0.84));
    if (!blob) return file;
    const baseName = file.name.replace(/\.[^/.]+$/, "");
    const ext = blob.type === "image/webp" ? "webp" : "jpg";
    return new File([blob], `${baseName}_optimized.${ext}`, { type: blob.type || "image/webp", lastModified: Date.now() });
  }

  function openHeroCropper(file, onComplete) {
    const root = document.getElementById("cropper-modal-root");
    if (!root) return;
    const objectUrl = URL.createObjectURL(file);

    root.innerHTML = `
      <div class="modal-backdrop modal-backdrop-soft" role="dialog" aria-modal="true" aria-label="Crop Image 16:9">
        <div class="cropper-dialog">
          <div class="cropper-head">
            <strong style="font-size:0.8rem;text-transform:uppercase;letter-spacing:0.14em;">Crop Image (16:9)</strong>
            <span class="text-muted">Drag kotak untuk geser • Tarik sudut kanan-bawah untuk resize</span>
            <button type="button" id="crop-close-btn" aria-label="Batal">&times;</button>
          </div>
          <div class="cropper-stage-wrap">
            <div class="cropper-stage" id="cropper-stage">
              <img id="cropper-img" src="${objectUrl}" alt="Crop preview" class="cropper-source-img">
              <div id="cropper-box" class="cropper-box">
                <div id="cropper-handle" class="cropper-handle"></div>
              </div>
            </div>
          </div>
          <div class="cropper-hint">Rasio 16:9 terkunci — pilih area yang ingin tampil di Hero Slider home</div>
          <div class="cropper-foot">
            <button type="button" id="crop-cancel-btn" class="btn-secondary">Batal</button>
            <button type="button" id="crop-confirm-btn" class="btn-primary">Gunakan Crop Ini</button>
          </div>
        </div>
      </div>
    `;

    const imgEl = document.getElementById("cropper-img");
    const boxEl = document.getElementById("cropper-box");
    const handleEl = document.getElementById("cropper-handle");
    const ASPECT = 16 / 9;

    let rect = { x: 0, y: 0, w: 100, h: 56 };
    let imgW = 0;
    let imgH = 0;

    function applyBox() {
      boxEl.style.left = `${rect.x}px`;
      boxEl.style.top = `${rect.y}px`;
      boxEl.style.width = `${rect.w}px`;
      boxEl.style.height = `${rect.h}px`;
    }

    imgEl.addEventListener("load", () => {
      imgW = imgEl.clientWidth;
      imgH = imgEl.clientHeight;
      let w = imgW * 0.9;
      let h = w / ASPECT;
      if (h > imgH * 0.9) { h = imgH * 0.9; w = h * ASPECT; }
      rect = { x: (imgW - w) / 2, y: (imgH - h) / 2, w, h };
      applyBox();
    });

    let dragMode = null;
    let startX = 0;
    let startY = 0;
    let startRect = null;

    boxEl.addEventListener("pointerdown", (e) => {
      e.preventDefault();
      dragMode = e.target === handleEl ? "resize" : "move";
      startX = e.clientX;
      startY = e.clientY;
      startRect = { ...rect };
      boxEl.setPointerCapture(e.pointerId);
    });

    boxEl.addEventListener("pointermove", (e) => {
      if (!dragMode || !startRect) return;
      const dx = e.clientX - startX;
      const dy = e.clientY - startY;
      if (dragMode === "move") {
        rect.x = Math.min(Math.max(0, startRect.x + dx), Math.max(0, imgW - rect.w));
        rect.y = Math.min(Math.max(0, startRect.y + dy), Math.max(0, imgH - rect.h));
      } else {
        const minW = Math.min(80, imgW);
        const maxW = Math.min(imgW - startRect.x, (imgH - startRect.y) * ASPECT);
        const nextW = Math.min(Math.max(minW, startRect.w + dx), maxW);
        rect.w = nextW;
        rect.h = nextW / ASPECT;
      }
      applyBox();
    });

    boxEl.addEventListener("pointerup", () => { dragMode = null; });

    const cleanup = () => { URL.revokeObjectURL(objectUrl); root.innerHTML = ""; };
    document.getElementById("crop-close-btn")?.addEventListener("click", cleanup);
    document.getElementById("crop-cancel-btn")?.addEventListener("click", cleanup);
    document.getElementById("crop-confirm-btn")?.addEventListener("click", () => {
      if (!imgW || !imgH) return;
      const scaleX = imgEl.naturalWidth / imgW;
      const scaleY = imgEl.naturalHeight / imgH;
      const sx = rect.x * scaleX;
      const sy = rect.y * scaleY;
      const sw = rect.w * scaleX;
      const sh = rect.h * scaleY;

      const outScale = Math.min(1, MAX_CROP_DIMENSION / Math.max(sw, sh));
      const canvas = document.createElement("canvas");
      canvas.width = Math.max(1, Math.round(sw * outScale));
      canvas.height = Math.max(1, Math.round(sh * outScale));
      const ctx = canvas.getContext("2d");
      if (!ctx) return;
      ctx.drawImage(imgEl, sx, sy, sw, sh, 0, 0, canvas.width, canvas.height);

      canvas.toBlob((blob) => {
        if (!blob) return;
        const baseName = file.name.replace(/\.[^/.]+$/, "");
        const ext = blob.type === "image/webp" ? "webp" : "jpg";
        const cropped = new File([blob], `${baseName}_cropped.${ext}`, {
          type: blob.type || "image/webp",
          lastModified: Date.now()
        });
        cleanup();
        onComplete(cropped);
      }, "image/webp", WEBP_QUALITY);
    });
  }

  // ─── Admin Memory Form (Create & Edit) ─────────────────────────────────────
  function initMemoryForm() {
    const form = document.getElementById("memory-form");
    if (!form) return;

    const isEditing = form.getAttribute("data-editing") === "true";
    const memoryId = form.getAttribute("data-memory-id") || "";
    const initialEl = document.getElementById("memory-form-initial");
    const initialData = (() => {
      try { return JSON.parse(initialEl?.textContent || "null"); } catch { return null; }
    })();

    let existingCoverUrl = initialData?.cover_image_url || "";
    let coverFile = null;
    let coverPreviewUrl = "";

    let existingGalleryUrls = (initialData?.post_images || []).map((i) => i.image_url);
    let galleryFiles = [];
    let galleryPreviews = [];

    const coverDropzone = document.getElementById("cover-dropzone");
    const coverInput = document.getElementById("cover-file-input");
    const coverGrid = document.getElementById("cover-preview-grid");
    const galleryInput = document.getElementById("gallery-file-input");
    const galleryGrid = document.getElementById("gallery-preview-grid");
    const submitBtn = document.getElementById("memory-submit-btn");

    function renderCover() {
      const hasCover = Boolean(existingCoverUrl || coverFile);
      if (coverDropzone) coverDropzone.classList.toggle("hidden", hasCover);
      if (!coverGrid) return;
      if (!hasCover) { coverGrid.innerHTML = ""; return; }

      const src = coverFile ? coverPreviewUrl : existingCoverUrl;
      const tag = coverFile ? "HERO NEW" : "HERO";
      coverGrid.innerHTML = `
        <div class="preview-card preview-card-hero">
          <img src="${src}" alt="Cover preview">
          <span class="preview-tag">${tag}</span>
          ${coverFile ? `<button type="button" class="preview-recrop-btn" id="cover-recrop-btn">Re-crop</button>` : ""}
          <button type="button" class="preview-remove-btn" id="cover-remove-btn" aria-label="Hapus foto sampul">&times;</button>
        </div>
      `;
      document.getElementById("cover-remove-btn")?.addEventListener("click", () => {
        if (coverPreviewUrl) URL.revokeObjectURL(coverPreviewUrl);
        coverFile = null;
        coverPreviewUrl = "";
        existingCoverUrl = "";
        renderCover();
      });
      document.getElementById("cover-recrop-btn")?.addEventListener("click", () => {
        if (!coverFile) return;
        openHeroCropper(coverFile, (cropped) => {
          if (coverPreviewUrl) URL.revokeObjectURL(coverPreviewUrl);
          coverFile = cropped;
          coverPreviewUrl = URL.createObjectURL(cropped);
          renderCover();
        });
      });
    }

    function renderGallery() {
      if (!galleryGrid) return;
      const cards = [];
      existingGalleryUrls.forEach((url, i) => {
        cards.push(`
          <div class="preview-card preview-card-square">
            <img src="${url}" alt="Gallery ${i + 1}">
            <span class="preview-tag">IMG ${i + 1}</span>
            <button type="button" class="preview-remove-btn" data-rm-existing="${i}" aria-label="Hapus foto">&times;</button>
          </div>
        `);
      });
      galleryPreviews.forEach((url, i) => {
        cards.push(`
          <div class="preview-card preview-card-square">
            <img src="${url}" alt="New ${i + 1}">
            <span class="preview-tag">NEW IMG</span>
            <button type="button" class="preview-remove-btn" data-rm-new="${i}" aria-label="Hapus foto">&times;</button>
          </div>
        `);
      });
      galleryGrid.innerHTML = cards.join("");

      galleryGrid.querySelectorAll("[data-rm-existing]").forEach((btn) => {
        btn.addEventListener("click", () => {
          existingGalleryUrls.splice(Number(btn.getAttribute("data-rm-existing")), 1);
          renderGallery();
        });
      });
      galleryGrid.querySelectorAll("[data-rm-new]").forEach((btn) => {
        btn.addEventListener("click", () => {
          const i = Number(btn.getAttribute("data-rm-new"));
          URL.revokeObjectURL(galleryPreviews[i]);
          galleryPreviews.splice(i, 1);
          galleryFiles.splice(i, 1);
          renderGallery();
        });
      });
    }

    coverInput?.addEventListener("change", () => {
      const file = coverInput.files?.[0];
      coverInput.value = "";
      if (!file) return;
      if (file.size > MAX_CLIENT_FILE_BYTES) {
        toast("Ukuran gambar terlalu besar (maks 25MB).", "error");
        return;
      }
      openHeroCropper(file, (cropped) => {
        if (coverPreviewUrl) URL.revokeObjectURL(coverPreviewUrl);
        coverFile = cropped;
        coverPreviewUrl = URL.createObjectURL(cropped);
        existingCoverUrl = "";
        renderCover();
      });
    });

    galleryInput?.addEventListener("change", async () => {
      const files = Array.from(galleryInput.files || []);
      galleryInput.value = "";
      for (const f of files) {
        if (f.size > MAX_CLIENT_FILE_BYTES) {
          toast(`"${f.name}" melebihi 25MB, dilewati.`, "error");
          continue;
        }
        try {
          const optimized = await optimizeImageFile(f);
          galleryFiles.push(optimized);
          galleryPreviews.push(URL.createObjectURL(optimized));
        } catch {
          toast(`Gagal memproses "${f.name}".`, "error");
        }
      }
      renderGallery();
    });

    async function uploadFile(file) {
      const fd = new FormData();
      fd.append("file", file);
      const res = await fetch("/api/upload", { method: "POST", body: fd });
      const data = await res.json();
      if (!res.ok || !data.url) throw new Error(data.error || "Upload gagal");
      return data.url;
    }

    form.addEventListener("submit", async (e) => {
      e.preventDefault();
      const title = document.getElementById("mf-title")?.value.trim() || null;
      const description = document.getElementById("mf-description")?.value.trim() || "";
      const date = document.getElementById("mf-date")?.value || "";
      const location = document.getElementById("mf-location")?.value.trim() || null;
      const mood = document.getElementById("mf-mood")?.value.trim() || null;
      const frameStyle = document.getElementById("mf-frame")?.value || "minimal";

      if (!description || !date) { toast("Cerita dan tanggal wajib diisi.", "error"); return; }
      if (!coverFile && !existingCoverUrl) { toast("Silakan unggah foto sampul terlebih dahulu.", "error"); return; }

      if (submitBtn) { submitBtn.disabled = true; submitBtn.textContent = "Menyimpan..."; }
      const loadingToast = toast(isEditing ? "Menyimpan perubahan..." : "Menyimpan memori...", "info", 0);

      try {
        let coverImageUrl = existingCoverUrl;
        if (coverFile) coverImageUrl = await uploadFile(coverFile);

        const newGalleryUrls = [];
        for (let i = 0; i < galleryFiles.length; i += 3) {
          const batch = galleryFiles.slice(i, i + 3);
          const urls = await Promise.all(batch.map(uploadFile));
          newGalleryUrls.push(...urls);
        }

        const payload = {
          title,
          coverImageUrl,
          heroImageUrl: coverImageUrl,
          frameStyle,
          description,
          memoryDate: new Date(date).toISOString(),
          location,
          mood,
          galleryImages: [...existingGalleryUrls, ...newGalleryUrls]
        };

        const url = isEditing ? `/api/memories/${encodeURIComponent(memoryId)}` : "/api/memories";
        const method = isEditing ? "PUT" : "POST";
        const res = await fetch(url, {
          method,
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(payload)
        });
        const result = await res.json();
        if (!res.ok || !result.success) throw new Error(result.error || "Gagal menyimpan memori.");

        loadingToast?.remove();
        toast(isEditing ? "Memori berhasil diperbarui!" : "Memori berhasil disimpan!", "success");
        setTimeout(() => { window.location.href = "/admin/posts"; }, 400);
      } catch (err) {
        loadingToast?.remove();
        toast(err.message || "Terjadi kesalahan saat menyimpan.", "error");
        if (submitBtn) {
          submitBtn.disabled = false;
          submitBtn.textContent = isEditing ? "Simpan Perubahan" : "Simpan Memori";
        }
      }
    });

    renderCover();
    renderGallery();
  }

  document.addEventListener("DOMContentLoaded", () => {
    initAdminLogin();
    initAdminActions();
    initMemoryForm();
  });
})();
