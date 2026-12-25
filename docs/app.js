(function () {
  // 1. Feature Showcase Tabs
  const FEATURES = {
    dash: {
      title: 'Dashboard Sistem, LED & Wi-Fi Dual Mode (AP / STA)',
      desc: 'Pantau kesehatan perangkat dan atur konektivitas dari satu halaman tanpa refresh berat.',
      points: [
        'Metrik real-time langsung dari /proc & /sys (RAM, ZRAM, eMMC, suhu CPU & modem, uptime, load).',
        'Kontrol layanan systemd (AdGuardHome, tailscaled, ModemManager) + tombol Tailscale Up.',
        'Kontrol LED board (red:power, green:wlan, blue:wan), Catatan Cepat, dan Audit Log.',
        'Mode Wi-Fi Hotspot (AP) dan Tangkap Wi-Fi Client/Travel (STA) dengan scan jaringan & auto-fallback.'
      ],
      preview:
`OPENSTICK HUB (Rust · 0.9 MB RAM)
-------------------------------------------
Uptime / Load   : 12j 45m · 0.18 0.12 0.08
RAM Available   : 250 MB / 378 MB (ZRAM 0M)
Suhu CPU/Modem  : 52.0°C / 54.0°C
Wi-Fi (wlan0)   : Client (STA) · Connected
AdGuardHome     : [active]  DNS :53  UI :3000
tailscaled      : [active]  Mesh VPN Ready
openstick-hub   : [active]  896 KB RSS`
    },
    sim: {
      title: 'Manajemen SIM, SMS, USSD & Voice Call',
      desc: 'Kendali penuh modem seluler 4G Qualcomm via ModemManager (mmcli) dengan auto-deteksi indeks modem.',
      points: [
        'Tampilkan Nomor SIM, Operator, Kualitas Sinyal, ICCID, IMSI, IMEI, dan teknologi akses.',
        'Switch cepat mode jaringan: 4G Only vs Auto 2G/3G/4G (4G Preferred) untuk USSD/Call non-VoLTE.',
        'Keypad interaktif untuk USSD (*888#, *808#, *363#) termasuk balas menu & tutup sesi.',
        'Kirim/Baca/Hapus SMS + Voice Call (Angkat, Tutup, dan kirim nada DTMF).'
      ],
      preview:
`[SIM CARD & MODEM]
Operator   : Telkomsel (4G LTE · 82%)
Mode       : allowed: 2g, 3g, 4g; preferred: 4g

[KEYPAD USSD / CALL]
> *888#  ->  "Sisa pulsa Rp 25.000
              Aktif s/d 30/12/2026
              1. Beli Paket  2. Info"

[KOTAK SMS]
+62812xxxx (Masuk): "Kode OTP Anda: 482910"`
    },
    mon: {
      title: 'Grafik Monitoring SVG (Zero JS Chart Library)',
      desc: 'Background thread Rust merekam metrik tiap 5 menit (maks 288 sampel = 24 jam) dan merender grafik SVG langsung di server.',
      points: [
        'Tidak perlu cronjob eksternal atau library Chart.js/ECharts berukuran ratusan KB.',
        '3 Grafik SVG inline: Memori & Swap (MB), Suhu CPU & Modem (°C), dan Traffic RX/TX wwan0.',
        'Data disimpan atomik (write-temp + rename) sehingga aman saat modem dicabut mendadak.',
        'Tabel 10 sampel terakhir + tombol Ambil Sampel Sekarang.'
      ],
      preview:
`[GRAFIK SVG SERVER-RENDERED · 24 JAM]
Memori & Swap (MB) : ▁▂▃▃▃▂▂▃▃▂  RAM: 127M | Swap: 0M
Suhu CPU & Modem   : ▃▃▄▄▄▃▃▄▄▄  CPU: 52°C | Mdm: 54°C
Traffic 4G (wwan0) : ▁▅▇▃▂▁▄▆▂▁  ↓142.4M / ↑18.9M

Retensi otomatis : 288 sampel (hemat eMMC 4 GB)`
    },
    rss: {
      title: 'RSS / Atom Reader Mode Baca Tanpa Gambar',
      desc: 'Baca berita atau blog favorit dengan kuota super irit langsung dari mini server modem Anda.',
      points: [
        'Parser RSS 2.0 & Atom murni Rust menggunakan quick-xml + auto-fetch tiap 30 menit.',
        'HTML sanitizer murni Rust membuang <img>, <script>, <style>, <iframe>, dan elemen iklan.',
        'Otomatis mengambil teks penuh artikel sumber jika feed hanya menyediakan ringkasan singkat.',
        'Filter per feed, filter belum dibaca, dan simpan status dibaca secara persisten.'
      ],
      preview:
`[RSS READER · MODE BACA TANPA GAMBAR]
• Rust 1.8x Released — Faster LTO & Smaller Binaries
  blog.rust-lang.org · 2026-12-25 14:00 · [Unread]
• Panduan Optimasi ZRAM di Embedded Linux ARM64
  kernel-notes.org · 2026-12-25 11:30 · [Dibaca]

Total ukuran halaman baca: ~4 KB (0 gambar, 0 tracker)`
    },
    files: {
      title: 'File Manager dengan Chunked Upload & Streaming',
      desc: 'Kelola file di eMMC OpenStick dari browser HP/PC tanpa memakan RAM besar.',
      points: [
        'Drag & drop multi-file dengan chunked upload 512 KB langsung ditulis ke disk (anti-OOM).',
        'Streaming download langsung dari file descriptor tanpa memuat seluruh file ke memori.',
        'Editor teks inline untuk file konfigurasi/skrip (<= 256 KB), mkdir, rename, dan hapus.',
        'Dilengkapi daftar PROTECTED_PATHS agar direktori sistem kritis tidak terhapus tidak sengaja.'
      ],
      preview:
`[FILE MANAGER :: /home/user]
[DIR] notes/         -        0755 user  2026-12-25
      script.sh      1.4 KB   0755 user  [DL] [Edit] [Ren]
      backup.tar.gz  48.2 MB  0644 user  [DL] [Ren] [Del]

Upload chunk 512 KB -> 100% selesai (RAM tetap < 3 MB)`
    },
    term: {
      title: 'Web Terminal PTY Native Rust & SSH HUD',
      desc: 'Akses shell penuh langsung dari browser maupun terminal HUD berwarna saat login SSH.',
      points: [
        'Linux PTY asli (posix_openpt, TIOCSWINSZ, setsid) berjalan langsung di proses Rust.',
        'Ring buffer 64 KB + idle timeout otomatis 20 menit menjaga memori tetap terkendali.',
        'Emulator VT100/ANSI vanilla JS mendukung warna 256-color, Ctrl+C/D/L/Z, panah, dan tombol HP.',
        'Subcommand `hud` menggantikan bash HUD lama dengan eksekusi native instan.'
      ],
      preview:
`+--------------------------------------------------------------+
| OPENSTICK HUD (RUST) :: ufi-001c 4G Modem Stick (aarch64)    |
+--------------------------------------------------------------+
[HARDWARE]  MSM8916 · CPU 54°C · RAM 127/378 MB (250 MB avail)
[SERVICES]  AdGuard=[ON] Tailscale=[ON] Hub=[ON] ZRAM=[ON]
[WEB GUI]   http://192.168.5.1/  |  Guide: /guide/
+--------------------------------------------------------------+`
    }
  };

  const stage = document.getElementById('feat-stage');
  const tabBtns = document.querySelectorAll('#feat-tabs .ftab');

  function renderFeature(key) {
    const f = FEATURES[key] || FEATURES.dash;
    const pts = f.points.map(p => '<li>' + p + '</li>').join('');
    stage.innerHTML =
      '<div class="feat-layout">' +
        '<div>' +
          '<h3>' + f.title + '</h3>' +
          '<p class="muted">' + f.desc + '</p>' +
          '<ul class="feat-list">' + pts + '</ul>' +
        '</div>' +
        '<div class="term-mock">' + f.preview.replace(/&/g, '&amp;').replace(/</g, '&lt;') + '</div>' +
      '</div>';
  }

  tabBtns.forEach(btn => {
    btn.addEventListener('click', () => {
      tabBtns.forEach(b => b.classList.remove('active'));
      btn.classList.add('active');
      renderFeature(btn.dataset.feat);
    });
  });
  renderFeature('dash');

  // 2. Interactive RAM Budget Simulator
  const USABLE_RAM = 378;
  const TOTAL_CAP = 378 + 256; // 378 MB RAM + 256 MB ZRAM
  const COMPONENTS = [
    { id: 'os', name: 'Debian ARM64 + ModemManager + NetworkMgr + SSH', mb: 60, on: true, locked: true },
    { id: 'rust', name: 'OpenStick Hub (Rust Static Binary)', mb: 1, on: true },
    { id: 'adguard', name: 'AdGuard Home (DNS :53, GOMEMLIMIT=40MiB)', mb: 33, on: true },
    { id: 'tailscale', name: 'Tailscale VPN (GOMEMLIMIT=32MiB)', mb: 36, on: true },
    { id: 'php', name: '[Lama] Lighttpd + PHP 8.4 CGI + OPcache', mb: 25, on: false },
    { id: 'mysql', name: '[Berat] MariaDB / MySQL Server', mb: 180, on: false },
    { id: 'docker', name: '[Berat] Docker Engine + 1 Container', mb: 140, on: false },
    { id: 'node', name: '[Berat] Node.js / Next.js SSR App', mb: 210, on: false }
  ];

  const togBox = document.getElementById('ram-toggles');

  function renderSim() {
    let used = 0;
    COMPONENTS.forEach(c => { if (c.on) used += c.mb; });
    const free = Math.max(0, USABLE_RAM - used);
    const pct = Math.min(100, Math.round((used / TOTAL_CAP) * 100));

    document.getElementById('sim-ram').textContent = used + ' MB';
    document.getElementById('sim-free').textContent = free + ' MB';
    const bar = document.getElementById('sim-bar');
    const st = document.getElementById('sim-status');
    const adv = document.getElementById('sim-advice');
    bar.style.width = pct + '%';

    if (used <= 200) {
      bar.className = 'fill fill-ok';
      st.innerHTML = '<span class="ok">Sangat Lega, Dingin &amp; Stabil 24/7</span>';
      adv.className = 'callout';
      adv.innerHTML = 'Sisa RAM fisik <strong>~' + free + ' MB</strong> tanpa menyentuh swap! Cocok untuk menyala nonstop 24 jam di modem OpenStick.';
    } else if (used <= 360) {
      bar.className = 'fill';
      bar.style.background = '#fbbf24';
      st.innerHTML = '<span class="warn">Cukup Ketat (Mulai Andalkan ZRAM)</span>';
      adv.className = 'callout callout-warn';
      adv.innerHTML = 'RAM fisik mulai menipis. Masih bisa berjalan dengan ZRAM 256 MB, namun hindari menjalankan banyak proses bersamaan.';
    } else {
      bar.className = 'fill fill-bad';
      bar.style.background = '';
      st.innerHTML = '<span class="bad">OVERLOAD / Risiko OOM Kill!</span>';
      adv.className = 'callout callout-bad';
      adv.innerHTML = 'Estimasi <strong>' + used + ' MB</strong> melampaui batas nyaman MSM8916! Berisiko hang, swap thrashing, panas berlebih, dan OOM Kill.';
    }
  }

  function buildToggles() {
    togBox.innerHTML = '';
    COMPONENTS.forEach(c => {
      const lbl = document.createElement('label');
      lbl.className = 'tog';
      const txt = document.createElement('span');
      txt.textContent = c.name + ' (' + c.mb + ' MB)';
      const inp = document.createElement('input');
      inp.type = 'checkbox';
      inp.checked = c.on;
      inp.disabled = !!c.locked;
      inp.onchange = () => { c.on = inp.checked; renderSim(); };
      lbl.appendChild(txt);
      lbl.appendChild(inp);
      togBox.appendChild(lbl);
    });
    renderSim();
  }

  document.getElementById('preset-rust').onclick = () => {
    COMPONENTS.forEach(c => {
      if (!c.locked) c.on = ['rust', 'adguard', 'tailscale'].includes(c.id);
    });
    buildToggles();
  };
  document.getElementById('preset-php').onclick = () => {
    COMPONENTS.forEach(c => {
      if (!c.locked) c.on = ['php', 'adguard', 'tailscale'].includes(c.id);
    });
    buildToggles();
  };
  document.getElementById('preset-heavy').onclick = () => {
    COMPONENTS.forEach(c => {
      if (!c.locked) c.on = ['rust', 'adguard', 'tailscale', 'mysql', 'docker', 'node'].includes(c.id);
    });
    buildToggles();
  };
  buildToggles();

  // 3. Copy Buttons
  document.querySelectorAll('.copy-btn').forEach(btn => {
    btn.addEventListener('click', async () => {
      const el = document.getElementById(btn.dataset.copy);
      if (!el) return;
      try {
        await navigator.clipboard.writeText(el.textContent);
        const orig = btn.textContent;
        btn.textContent = 'Disalin!';
        setTimeout(() => { btn.textContent = orig; }, 1400);
      } catch (e) {
        btn.textContent = 'Gagal';
      }
    });
  });

  // 4. Persistent Setup Checklist
  const STEPS = [
    'Pastikan modem berbasis Qualcomm MSM8916 dan sudah berjalan di Debian OpenStick ARM64',
    'Backup partisi EFS/IMEI (modemst1, modemst2, fsg, persist) sebelum modifikasi awal',
    'Clone repository openstick-dan-server-portable-rust ke modem via SSH',
    'Jalankan sudo bash install.sh (atau --with-addons untuk AdGuard + Tailscale)',
    'Buka http://192.168.5.1/ dan buat akun admin pertama pada halaman Setup Awal',
    'Ganti password SSH/sudo default OpenStick agar aman berjalan 24/7',
    'Hubungkan modem ke internet (4G SIM atau Tangkap Wi-Fi STA) & login Tailscale',
    'Cek suhu CPU/Modem, RAM available, dan pastikan pendinginan cukup untuk pemakaian 24 jam'
  ];
  const CHK_KEY = 'openstick_rust_checklist_v1';
  let saved = {};
  try { saved = JSON.parse(localStorage.getItem(CHK_KEY) || '{}'); } catch (e) {}

  function renderChecklist() {
    const list = document.getElementById('chk-list');
    list.innerHTML = '';
    let done = 0;
    STEPS.forEach((txt, idx) => {
      const k = 'step_' + idx;
      if (saved[k]) done++;
      const lbl = document.createElement('label');
      lbl.className = 'chk-item' + (saved[k] ? ' done' : '');
      const inp = document.createElement('input');
      inp.type = 'checkbox';
      inp.checked = !!saved[k];
      inp.onchange = () => {
        saved[k] = inp.checked;
        try { localStorage.setItem(CHK_KEY, JSON.stringify(saved)); } catch (e) {}
        renderChecklist();
      };
      const sp = document.createElement('span');
      sp.textContent = (idx + 1) + '. ' + txt;
      lbl.appendChild(inp);
      lbl.appendChild(sp);
      list.appendChild(lbl);
    });
    document.getElementById('chk-prog').textContent = done + ' / ' + STEPS.length;
    document.getElementById('chk-bar').style.width = Math.round((done / STEPS.length) * 100) + '%';
  }

  document.getElementById('chk-reset').onclick = () => {
    saved = {};
    try { localStorage.removeItem(CHK_KEY); } catch (e) {}
    renderChecklist();
  };
  renderChecklist();
})();
