#!/bin/bash
# Installer 1-Perintah untuk OpenStick Hub (Rust Edition)
# Penggunaan di perangkat OpenStick (Debian ARM64):
#   sudo bash install.sh                 # Pasang OpenStick Hub Rust + ZRAM + WWAN MSS + HUD
#   sudo bash install.sh --with-addons   # Sekalian pasang AdGuard Home + Tailscale (auto-start)
#   sudo bash install.sh --build         # Compile dari source Rust (butuh cargo/rustc)
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")" && pwd)"
DEPLOY_DIR="$REPO_ROOT/deploy"
DIST_BIN="$REPO_ROOT/dist/openstick-hub-aarch64-musl"
WITH_ADDONS=0
FORCE_BUILD=0

for arg in "$@"; do
  case "$arg" in
    --with-addons) WITH_ADDONS=1 ;;
    --build) FORCE_BUILD=1 ;;
    -h|--help)
      echo "Penggunaan: sudo bash $0 [--with-addons] [--build]"
      echo "  --with-addons  Sekalian pasang AdGuard Home (DNS :53, UI :3000) + Tailscale auto-start"
      echo "  --build        Build ulang binary dari source Rust (memerlukan cargo/rustc)"
      exit 0
      ;;
    *) echo "Opsi tidak dikenal: $arg" >&2; exit 1 ;;
  esac
done

if [ "$(id -u)" -ne 0 ]; then
  echo "Harap jalankan dengan sudo: sudo bash $0 $*" >&2
  exit 1
fi

ARCH="$(uname -m)"
SRC_BIN=""

echo "=== OpenStick Hub (Rust Edition) Installer ==="
echo "Arsitektur terdeteksi: $ARCH"

if [ "$FORCE_BUILD" -eq 0 ] && [ "$ARCH" = "aarch64" ] && [ -f "$DIST_BIN" ]; then
  echo "[1/6] Menggunakan binary statis ARM64 siap pakai (1.1 MB, 0 dependency)..."
  if [ -f "$REPO_ROOT/dist/SHA256SUMS" ] && command -v sha256sum >/dev/null 2>&1; then
    (cd "$REPO_ROOT/dist" && sha256sum -c SHA256SUMS)
  fi
  SRC_BIN="$DIST_BIN"
else
  echo "[1/6] Mengompilasi dari source Rust..."
  if ! command -v cargo >/dev/null 2>&1; then
    echo "Error: cargo tidak ditemukan. Di OpenStick ARM64, pastikan file dist/openstick-hub-aarch64-musl tersedia." >&2
    exit 1
  fi
  (cd "$REPO_ROOT" && cargo build --release)
  SRC_BIN="$REPO_ROOT/target/release/openstick-hub"
fi

echo "[2/6] Menonaktifkan web server lama pada port 80 (jika ada)..."
for old_svc in openstick-webui lighttpd nginx apache2; do
  if systemctl is-active --quiet "$old_svc" 2>/dev/null || systemctl is-enabled --quiet "$old_svc" 2>/dev/null; then
    echo "  -> Stop & disable $old_svc"
    systemctl disable --now "$old_svc" >/dev/null 2>&1 || true
  fi
done

echo "[3/6] Memasang binary openstick-hub & symlink HUD..."
install -m 0755 "$SRC_BIN" /usr/local/bin/openstick-hub
ln -sf /usr/local/bin/openstick-hub /usr/local/bin/openstick-hud
ln -sf /usr/local/bin/openstick-hub /usr/local/bin/hud
mkdir -p /var/lib/openstick-hub
chmod 0750 /var/lib/openstick-hub

echo "[4/6] Memasang tuning RAM (sysctl), profile HUD, ZRAM, WWAN-MSS & service..."
install -m 0644 "$DEPLOY_DIR/99-openstick-ram.conf" /etc/sysctl.d/99-openstick-ram.conf
sysctl --system >/dev/null 2>&1 || true
install -m 0644 "$DEPLOY_DIR/openstick-hud.sh" /etc/profile.d/openstick-hud.sh
install -m 0644 "$DEPLOY_DIR/openstick-hub.service" /etc/systemd/system/openstick-hub.service
install -m 0644 "$DEPLOY_DIR/zram-swap.service" /etc/systemd/system/zram-swap.service
install -m 0644 "$DEPLOY_DIR/wwan-mss.service" /etc/systemd/system/wwan-mss.service

systemctl daemon-reload
systemctl enable --now zram-swap.service >/dev/null 2>&1 || true
systemctl enable --now wwan-mss.service >/dev/null 2>&1 || true
systemctl enable --now openstick-hub.service

if [ "$WITH_ADDONS" -eq 1 ]; then
  echo "[5/6] Memasang AdGuard Home & Tailscale (ARM64, hemat RAM + fix DNS port 53)..."
  if [ "$ARCH" != "aarch64" ]; then
    echo "  -> --with-addons saat ini otomatis untuk ARM64 (aarch64)." >&2
  else
    TMP_ADD="$(mktemp -d)"
    trap 'rm -rf "$TMP_ADD"' EXIT

    echo "  -> Mengunduh AdGuard Home ARM64..."
    curl -fsSL -o "$TMP_ADD/agh.tar.gz" "https://static.adtidy.org/adguardhome/release/AdGuardHome_linux_arm64.tar.gz"
    mkdir -p /opt/AdGuardHome
    chmod 0700 /opt/AdGuardHome
    tar -xzf "$TMP_ADD/agh.tar.gz" -C "$TMP_ADD"
    install -m 0755 "$TMP_ADD/AdGuardHome/AdGuardHome" /opt/AdGuardHome/AdGuardHome
    install -m 0644 "$DEPLOY_DIR/AdGuardHome.service" /etc/systemd/system/AdGuardHome.service

    echo "  -> Mengunduh Tailscale ARM64 terbaru..."
    TS_FILE="$(curl -fsSL "https://pkgs.tailscale.com/stable/" | grep -oE 'tailscale_[0-9]+\.[0-9]+\.[0-9]+_arm64\.tgz' | head -n 1)"
    curl -fsSL -o "$TMP_ADD/ts.tgz" "https://pkgs.tailscale.com/stable/${TS_FILE}"
    mkdir -p "$TMP_ADD/ts"
    tar -xzf "$TMP_ADD/ts.tgz" -C "$TMP_ADD/ts"
    TS_DIR="$(find "$TMP_ADD/ts" -maxdepth 1 -type d -name 'tailscale_*' | head -n 1)"
    install -m 0755 "$TS_DIR/tailscale" /usr/bin/tailscale
    install -m 0755 "$TS_DIR/tailscaled" /usr/sbin/tailscaled
    mkdir -p /var/lib/tailscale
    install -m 0644 "$DEPLOY_DIR/tailscaled.service" /etc/systemd/system/tailscaled.service

    echo "  -> Mengatur NetworkManager agar port 53 tidak bentrok dengan dnsmasq..."
    mkdir -p /etc/NetworkManager/conf.d /etc/NetworkManager/dnsmasq-shared.d
    install -m 0644 "$DEPLOY_DIR/10-dns-default.conf" /etc/NetworkManager/conf.d/10-dns-default.conf
    install -m 0644 "$DEPLOY_DIR/10-adguard-dns.conf" /etc/NetworkManager/dnsmasq-shared.d/10-adguard-dns.conf

    systemctl daemon-reload
    systemctl enable --now tailscaled.service
    systemctl enable AdGuardHome.service
    systemctl restart NetworkManager || true
    sleep 2
    systemctl restart AdGuardHome.service || true
    echo "  -> AdGuard Home Setup Wizard aktif di http://192.168.5.1:3000/"
    echo "  -> Untuk login Tailscale, jalankan: sudo tailscale up (atau klik tombol di Dashboard)"
  fi
else
  echo "[5/6] Melewati add-ons (jalankan dengan --with-addons jika ingin pasang AdGuard + Tailscale)."
fi

echo "[6/6] Selesai!"
echo "-------------------------------------------------------------------"
echo "  OpenStick Hub (Rust) : http://192.168.5.1/  atau  http://192.168.4.1/"
echo "  Panduan Interaktif   : http://192.168.5.1/guide/"
echo "  SSH HUD              : ketik 'hud'"
echo "  Cek Status Service   : systemctl status openstick-hub"
echo "-------------------------------------------------------------------"
echo "Buka halaman Web UI untuk membuat username & password admin pertama."
