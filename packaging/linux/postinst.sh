#!/bin/sh
# CFA4 .deb post-install and post-remove: refresh the desktop, MIME and icon caches.
# Every tool is optional; missing ones are skipped.
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database -q /usr/share/applications || true
fi
if command -v update-mime-database >/dev/null 2>&1; then
  update-mime-database /usr/share/mime || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
fi
if command -v udevadm >/dev/null 2>&1; then
  udevadm control --reload-rules || true
  udevadm trigger --subsystem-match=hidraw || true
fi
# PG-V3 begin (CFA4-DATA-PG-001 §2.8, D-4): a PostgreSQL 18 or newer server is already here and the
# installing user is known: set up the CFA4 cluster for that user. Nothing is installed here (dpkg holds its
# lock, so a postinst cannot call apt); a missing server is offered by CFA4 through its system helper.
if [ "$1" = configure ] && [ -x /usr/libexec/cfa4/cfa4-db-setup ]; then
  pg_new=0
  for pg_initdb in /usr/lib/postgresql/*/bin/initdb; do
    [ -f "$pg_initdb" ] || continue
    pg_major=${pg_initdb#/usr/lib/postgresql/}
    pg_major=${pg_major%%/*}
    case $pg_major in ''|*[!0-9]*) continue ;; esac
    [ "$pg_major" -ge 18 ] && pg_new=1
  done
  pg_user=${SUDO_USER:-}
  if [ "$pg_new" = 1 ] && [ -n "$pg_user" ] && [ "$pg_user" != root ] && id "$pg_user" >/dev/null 2>&1; then
    /usr/libexec/cfa4/cfa4-db-setup --os-user "$pg_user" || echo "cfa4: the PostgreSQL cluster setup failed; CFA4 offers it again from Settings" >&2
  fi
fi
# PG-V3 end
exit 0
