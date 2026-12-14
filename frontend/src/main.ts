interface VideoInfo {
  id: string;
  title: string;
  author: string;
  author_id: string;
  avatar: string | null;
  cover: string | null;
  duration: number;
  video: string | null;
  video_hd: string | null;
  music: string | null;
  images: string[];
}

interface RecentItem {
  url: string;
  title: string;
}

const RECENT_KEY = "download-aja:recent";

const $ = <T extends HTMLElement>(id: string): T => {
  const el = document.getElementById(id);
  if (!el) throw new Error(`Elemen #${id} tidak ada`);
  return el as T;
};

const input = $<HTMLInputElement>("url");
const btnGo = $<HTMLButtonElement>("btn-go");
const btnPaste = $<HTMLButtonElement>("btn-paste");
const hint = $("hint");
const result = $("result");
const recentBox = $("recent");
const toastEl = $("toast");

let toastTimer: number | undefined;
function toast(msg: string): void {
  toastEl.textContent = msg;
  toastEl.classList.add("show");
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => toastEl.classList.remove("show"), 2400);
}

function esc(s: string): string {
  return s.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c] as string);
}

function fmtDuration(sec: number): string {
  const m = Math.floor(sec / 60);
  const s = String(sec % 60).padStart(2, "0");
  return `${m}:${s}`;
}

function dlLink(url: string, name: string): string {
  return `/api/download?u=${encodeURIComponent(url)}&name=${encodeURIComponent(name)}`;
}

function setLoading(on: boolean): void {
  btnGo.disabled = on;
  btnGo.textContent = on ? "Bentar..." : "Gaskeun";
  if (on) {
    result.innerHTML = `
      <div class="card skeleton" aria-label="Memuat">
        <div class="sk-cover"></div>
        <div class="sk-lines"><i></i><i></i><i></i></div>
      </div>`;
  }
}

function showError(msg: string): void {
  result.innerHTML = `<div class="card error"><b>Yah, gagal.</b><p>${esc(msg)}</p></div>`;
}

function render(v: VideoInfo): void {
  const base = `download-aja-${v.id}`;
  const buttons: string[] = [];
  if (v.video) buttons.push(`<a class="btn btn-go" href="${dlLink(v.video, base + ".mp4")}">Simpan tanpa watermark</a>`);
  if (v.video_hd) buttons.push(`<a class="btn btn-hd" href="${dlLink(v.video_hd, base + "-hd.mp4")}">Versi HD</a>`);
  if (v.music) buttons.push(`<a class="btn btn-ghost" href="${dlLink(v.music, base + ".mp3")}">Musiknya aja (MP3)</a>`);

  const photos = v.images.length
    ? `<div class="photos"><p><b>${v.images.length} foto</b> di postingan ini</p>
        <div class="photo-grid">${v.images
          .map((src, i) => `<a href="${dlLink(src, `${base}-${i + 1}.jpg`)}" title="Simpan foto ${i + 1}"><img loading="lazy" src="${esc(src)}" alt="Foto ${i + 1}" /></a>`)
          .join("")}</div></div>`
    : "";

  result.innerHTML = `
    <article class="card">
      ${v.cover ? `<img class="cover" src="${esc(v.cover)}" alt="" />` : ""}
      <div class="info">
        <p class="who">${esc(v.author || "Kreator")}${v.author_id ? ` <span>@${esc(v.author_id)}</span>` : ""}</p>
        <h3>${esc(v.title)}</h3>
        ${v.duration ? `<p class="meta">Durasi ${fmtDuration(v.duration)}</p>` : ""}
        <div class="actions">${buttons.join("")}</div>
      </div>
      ${photos}
    </article>`;
  result.querySelector(".card")?.classList.add("pop");
}

function loadRecent(): RecentItem[] {
  try {
    return JSON.parse(localStorage.getItem(RECENT_KEY) ?? "[]") as RecentItem[];
  } catch {
    return [];
  }
}

function saveRecent(item: RecentItem): void {
  try {
    const list = [item, ...loadRecent().filter((r) => r.url !== item.url)].slice(0, 5);
    localStorage.setItem(RECENT_KEY, JSON.stringify(list));
  } catch {
    /* storage penuh atau diblokir, abaikan */
  }
  renderRecent();
}

function renderRecent(): void {
  const list = loadRecent();
  recentBox.hidden = list.length === 0;
  if (!list.length) return;
  recentBox.innerHTML =
    `<p>Barusan kamu cek</p>` +
    list.map((r, i) => `<button type="button" class="chip" data-i="${i}">${esc(r.title.slice(0, 36))}</button>`).join("");
  recentBox.querySelectorAll<HTMLButtonElement>(".chip").forEach((chip) =>
    chip.addEventListener("click", () => {
      const item = list[Number(chip.dataset.i)];
      if (item) {
        input.value = item.url;
        void go();
      }
    }),
  );
}

async function go(): Promise<void> {
  const raw = input.value.trim();
  if (!raw) {
    hint.textContent = "Linknya masih kosong nih. Tempel dulu ya.";
    hint.classList.add("warn");
    input.focus();
    return;
  }
  hint.classList.remove("warn");
  setLoading(true);
  try {
    const res = await fetch("/api/resolve", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ url: raw }),
    });
    const data = (await res.json()) as VideoInfo & { error?: string };
    if (!res.ok) throw new Error(data.error ?? "Terjadi kesalahan.");
    render(data);
    saveRecent({ url: raw, title: data.title });
  } catch (e) {
    showError(e instanceof Error ? e.message : "Koneksi bermasalah. Coba lagi.");
  } finally {
    btnGo.disabled = false;
    btnGo.textContent = "Gaskeun";
  }
}

btnGo.addEventListener("click", () => void go());
input.addEventListener("keydown", (e) => {
  if (e.key === "Enter") void go();
});

btnPaste.addEventListener("click", async () => {
  try {
    const text = await navigator.clipboard.readText();
    if (!text.trim()) return toast("Clipboard kamu kosong");
    input.value = text.trim();
    toast("Link ditempel");
    void go();
  } catch {
    toast("Browser nggak kasih akses clipboard. Tempel manual ya.");
    input.focus();
  }
});

renderRecent();
