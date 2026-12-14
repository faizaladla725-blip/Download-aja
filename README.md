# Download Aja

Website download video TikTok tanpa watermark. Backend Rust (Axum), frontend TypeScript (Vite).

## Struktur
- `backend/`  : API Rust. `POST /api/resolve`, `GET /api/download`, plus serve file statis.
- `frontend/` : UI TypeScript (Vite, tanpa framework).

## Jalankan (development)
```bash
# terminal 1
cd backend && cargo run          # http://localhost:8080

# terminal 2
cd frontend && npm install && npm run dev   # http://localhost:5173 (proxy /api ke :8080)
```

## Produksi
```bash
cd frontend && npm install && npm run build
cd ../backend && cargo build --release
STATIC_DIR=../frontend/dist PORT=8080 ./target/release/download-aja
```

## Konfigurasi (env)
- `PORT` (default 8080)
- `STATIC_DIR` (default `../frontend/dist`)
- `PROVIDER_URL` (default `https://www.tikwm.com/api/`): layanan pihak ketiga yang mengurai link TikTok.
  Kalau layanan ini berubah/mati, ganti URL-nya atau sesuaikan fungsi `resolve` di `backend/src/main.rs`.

## Catatan
- Proxy unduhan hanya mengizinkan host CDN tertentu (`ALLOWED_DOWNLOAD_HOSTS`) dan hanya HTTPS, untuk mencegah SSRF.
- Sebelum dipublikasikan, tambahkan rate limiting (mis. `tower_governor`) dan cek Ketentuan Layanan TikTok serta hak cipta konten.
- Kode ini belum dikompilasi/diuji di lingkungan ini (tanpa akses internet), jalankan `cargo check` dan `npm run build` dulu.
