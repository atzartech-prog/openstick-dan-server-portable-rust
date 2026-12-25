# OpenStick Hub & Mini Server Portable — Rust Edition

[![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust)](https://www.rust-lang.org/)
[![Target](https://img.shields.io/badge/Target-aarch64--unknown--linux--musl-38bdf8)](#build-dari-source-rust)
[![Binary Size](https://img.shields.io/badge/Binary-1.1%20MB%20Static-4ade80)](#perbandingan-performa-php-vs-rust)
[![RAM Usage](https://img.shields.io/badge/RAM%20Idle-~0.9%20MB%20RSS-22c55e)](#perbandingan-performa-php-vs-rust)

Port ulang **ultra-ringan** dalam bahasa **Rust (single static binary)** dari proyek [`atzartech-prog/openstick-dan-server-portable`](https://github.com/atzartech-prog/openstick-dan-server-portable) untuk mengubah modem USB 4G Qualcomm MSM8916 (**OpenStick** — UFI001C, JZ01-45, UZ801, UFI003, dll.) menjadi **mini server portable 24/7** dengan konsumsi RAM di bawah **1 MB**.

> **Halaman Showcase & Panduan Interaktif (GitHub Pages):**
> [https://atzartech-prog.github.io/openstick-dan-server-portable-rust/](https://atzartech-prog.github.io/openstick-dan-server-portable-rust/)

> **Catatan Keamanan & Privasi**
> Repositori ini **100% bersih dari kredensial pribadi** (tanpa password default, tanpa token/API key, tanpa Wi-Fi PSK, tanpa state Tailscale/AdGuard, dan tanpa database pribadi). Pada akses pertama, halaman **Setup Awal** akan meminta Anda membuat akun admin sendiri (disimpan terenkripsi **bcrypt**).

---

## Perbandingan Performa (PHP vs Rust)

Diukur langsung pada perangkat OpenStick MSM8916 (Debian 12 ARM64, RAM usable ~378 MB, 4x Cortex-A53):

| Metrik | Versi PHP (`lighttpd + php-cgi + sqlite`) | Versi Rust (`openstick-hub`) |
| :--- | :---: | :---: |
| **Runtime & Web Server** | Lighttpd + PHP 8.4 CGI + FastCGI + Cron + PTY daemon | **1 binary statis tunggal** (0 dependency!) |
| **Ukuran Binary / Stack** | ~40+ MB paket Debian (`php`, `lighttpd`, `libxml`, `sqlite`) | **1,1 MB** (`aarch64-unknown-linux-musl`) |
| **Konsumsi RAM (RSS)** | ~22–35 MB | **~0,9 MB (896 KB)** saat idle / ~3 MB aktif |
| **Web Terminal PTY** | Daemon PHP + Unix socket + `script` | **Native Linux PTY** (`posix_openpt`) di Rust |
| **Background Tasks** | Cron eksternal (`openstick-collect` & `rss-fetch`) | **Built-in background threads** (5m & 30m) |
| **Panduan Interaktif** | Folder statis + `telemetry.php` | **Tertanam di binary** (`/guide/` + live telemetry) |

---

## Instalasi Instan di Modem OpenStick (Tanpa Install Rust!)

Repositori ini menyertakan binary statis ARM64 siap pakai (`dist/openstick-hub-aarch64-musl` + `SHA256SUMS`), sehingga Anda cukup `git clone` langsung di modem OpenStick dan menjalankan 1 perintah:

```bash
git clone https://github.com/atzartech-prog/openstick-dan-server-portable-rust.git
cd openstick-dan-server-portable-rust
sudo bash install.sh
```

### Opsional: Sekalian Pasang AdGuard Home + Tailscale (Auto-Start)
Ingin langsung menyertakan **AdGuard Home** (DNS AdBlocker port `53`, Web UI `:3000`, limit RAM `GOMEMLIMIT=40MiB`, plus fix bentrok `dnsmasq` NetworkManager) dan **Tailscale** (`GOMEMLIMIT=32MiB`)?

```bash
sudo bash install.sh --with-addons
```

Setelah instalasi selesai (~10 detik):
1. Buka **`http://192.168.5.1/`** (via USB RNDIS) atau **`http://192.168.4.1/`** (via Wi-Fi Hotspot).
2. Buat **username & password admin pertama** pada halaman **Setup Awal**.
3. Buka **`http://192.168.5.1/guide/`** untuk panduan interaktif + live telemetry perangkat Anda.
4. Ketik **`hud`** di terminal SSH untuk menampilkan ringkasan hardware & layanan secara instan.

---

## Fitur Lengkap

1. **Dashboard Sistem & Jaringan**
   - Monitoring real-time RAM, ZRAM/Swap, partisi eMMC, suhu CPU & modem, uptime, load average, dan status layanan (`AdGuardHome`, `tailscaled`, `ModemManager`, `openstick-hub`, `zram-swap`).
   - Kontrol LED board (`/sys/class/leds`), start/stop/restart layanan, Tailscale Up / cek login URL, ganti password web, dan reboot.
   - Manajemen **Wi-Fi Hotspot (AP)** dan **Tangkap Wi-Fi Client / Travel (STA)** lengkap dengan pemindai Wi-Fi sekitar & auto-fallback ke Hotspot bila gagal konek.
   - **Catatan Cepat** dan **Audit Log** (20 aktivitas terakhir) dengan penyimpanan atomik anti-korupsi.
2. **SIM, SMS, USSD & Voice Call (`mmcli`)**
   - Info SIM (Nomor, Operator, Sinyal, ICCID, IMSI, IMEI), switch mode **4G Only** / **Auto 2G/3G/4G**.
   - Keypad USSD (`*888#`, `*808#`, `*363#`) + sesi balas menu interaktif, Voice Call + DTMF, serta Kirim/Baca/Hapus SMS.
3. **Grafik Monitoring SVG (Zero JS Chart Library)**
   - Background collector otomatis tiap 5 menit (retensi 288 sampel = 24 jam) dengan 3 grafik **SVG inline** server-rendered: Memori & Swap, Suhu CPU & Modem, serta Traffic 4G `wwan0`.
4. **RSS / Atom Reader Mode Baca Tanpa Gambar**
   - Parser XML murni Rust (`quick-xml`), refresh otomatis tiap 30 menit, serta HTML sanitizer murni Rust yang membuang gambar/script/iklan agar hemat bandwidth & RAM.
5. **File Manager Lengkap**
   - Browse direktori, drag & drop **chunked upload 512 KB**, **streaming download** langsung dari disk (0 RAM bloat), editor teks inline (<= 256 KB), buat folder, rename, dan hapus dengan proteksi direktori sistem.
6. **Web Terminal PTY Native Rust**
   - Real Linux PTY (`/bin/bash -il`) langsung di dalam proses Rust + emulator VT100/ANSI vanilla JS yang ringan (mendukung tombol shortcut HP, resize otomatis, dan idle timeout).
7. **Panduan Interaktif (`/guide/`) & SSH HUD (`hud`)**
   - Panduan flashing, tuning server, simulator anggaran RAM, checklist progres, dan live telemetry JSON (`/guide/telemetry.php`), plus SSH HUD native Rust (`openstick-hub hud`).

---

## Struktur Repositori

```text
.
├── README.md
├── install.sh                         # Installer 1-perintah (pakai prebuilt ARM64 atau --build / --with-addons)
├── uninstall.sh                       # Uninstaller bersih
├── Cargo.toml / Cargo.lock            # Manifest Rust (100% pure Rust, 0 dependency C)
├── .cargo/config.toml                 # Cross-compile ARM64 musl menggunakan rust-lld
├── assets/guide.html                  # Panduan interaktif yang tertanam ke binary
├── dist/
│   ├── openstick-hub-aarch64-musl     # Binary statis ARM64 siap pakai (1.1 MB)
│   └── SHA256SUMS                     # Checksum verifikasi integritas binary
├── deploy/
│   ├── openstick-hub.service          # Systemd unit (MemoryMax=48M)
│   ├── zram-swap.service              # ZRAM swap 256 MB (zstd/lz4)
│   ├── wwan-mss.service               # TCP MSS clamping nftables di wwan0
│   ├── 99-openstick-ram.conf          # Tuning kernel VM untuk RAM kecil
│   ├── openstick-hud.sh               # Auto-tampil HUD saat login SSH
│   ├── AdGuardHome.service            # Unit AdGuard Home hemat RAM (GOMEMLIMIT=40MiB)
│   ├── AdGuardHome.yaml.example       # Template konfigurasi AdGuard Home (tanpa kredensial)
│   ├── tailscaled.service             # Unit Tailscale hemat RAM (GOMEMLIMIT=32MiB)
│   ├── 10-dns-default.conf            # Fix NetworkManager agar tidak bentrok port 53
│   └── 10-adguard-dns.conf            # Set dnsmasq shared DHCP-only agar port 53 milik AdGuard
├── docs/                              # Website GitHub Pages (HTML, CSS, Vanilla JS)
│   ├── index.html
│   ├── style.css
│   └── app.js
└── src/
    ├── main.rs                        # CLI entrypoint: serve | hud | collect | rss-fetch
    ├── server.rs                      # HTTP server (tiny_http), auth, CSRF, multipart, router
    ├── html.rs                        # Server-rendered HTML templates & VT100 terminal JS
    ├── store.rs                       # Atomic JSON persistence & bcrypt sessions
    ├── sysinfo.rs                     # Native /proc, /sys, mmcli, nmcli, systemctl, LEDs
    ├── fm.rs                          # File Manager backend
    ├── pty.rs                         # Native Linux PTY manager (libc)
    ├── rss.rs                         # RSS/Atom parser (quick-xml) & HTML reader sanitizer
    ├── svg.rs                         # Server-side inline SVG chart generator
    └── hud.rs                         # Native Rust SSH HUD
```

---

## Build dari Source Rust

Karena seluruh dependensi adalah **100% pure Rust** (tanpa library C/OpenSSL/SQLite C), Anda bisa melakukan cross-compile ke **ARM64 statis** di PC Linux/macOS/WSL hanya dengan `rustup` + `rust-lld` bawaan Rust:

```bash
rustup target add aarch64-unknown-linux-musl
cargo build --release --target aarch64-unknown-linux-musl
ls -lh target/aarch64-unknown-linux-musl/release/openstick-hub
```

Atau jalankan langsung di PC lokal (`x86_64`) untuk pengujian:

```bash
cargo run --release -- serve --bind 127.0.0.1:8080 --data-dir /tmp/openstick-test
# Buka http://127.0.0.1:8080/
```

### Subcommand CLI

```bash
openstick-hub serve [--bind 0.0.0.0:80] [--data-dir /var/lib/openstick-hub]
openstick-hub hud
openstick-hub collect [--data-dir /var/lib/openstick-hub]
openstick-hub rss-fetch [--data-dir /var/lib/openstick-hub]
```

---

## Lisensi & Kredit

Berdasarkan arsitektur dan fitur dari proyek [`atzartech-prog/openstick-dan-server-portable`](https://github.com/atzartech-prog/openstick-dan-server-portable), ditulis ulang sepenuhnya dalam bahasa **Rust** untuk performa maksimal dan efisiensi memori ekstrem pada perangkat OpenStick MSM8916.
