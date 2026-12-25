#!/bin/bash
# Uninstaller untuk OpenStick Hub (Rust Edition)
set -euo pipefail

if [ "$(id -u)" -ne 0 ]; then
  echo "Harap jalankan dengan sudo: sudo bash $0" >&2
  exit 1
fi

echo "Menghentikan dan menghapus OpenStick Hub (Rust)..."
systemctl disable --now openstick-hub.service >/dev/null 2>&1 || true
rm -f /etc/systemd/system/openstick-hub.service \
      /etc/profile.d/openstick-hud.sh \
      /etc/sysctl.d/99-openstick-ram.conf \
      /usr/local/bin/openstick-hub \
      /usr/local/bin/openstick-hud \
      /usr/local/bin/hud
systemctl daemon-reload
echo "Binary & service dihapus. Data tersimpan di /var/lib/openstick-hub (hapus manual jika tidak diperlukan)."
