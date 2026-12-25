# Auto-show OpenStick HUD (Rust) on interactive terminal login
case "$-" in
  *i*)
    if [ -t 1 ] && [ -z "${OPENSTICK_HUD_SHOWN:-}" ] && [ -x /usr/local/bin/openstick-hub ]; then
      export OPENSTICK_HUD_SHOWN=1
      /usr/local/bin/openstick-hub hud
    fi
    ;;
esac
