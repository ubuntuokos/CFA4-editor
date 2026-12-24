#!/bin/sh
# cfa4-live-studio .deb post-install and post-remove (CFA4-SECURITY-001 1.2, C3): load the AppArmor
# profile of the studio host, or unload it on removal. Both are optional: where AppArmor is missing or
# disabled (a container, another LSM) the profile is skipped and the package installs anyway; the engine's
# `security.status` then reports the missing protection and the browser source does not start (plan D4).
PROFILE=/etc/apparmor.d/cfa4-studio-host
case "$1" in
  configure|"")
    if command -v apparmor_parser >/dev/null 2>&1 && [ -f "$PROFILE" ]; then
      apparmor_parser -r -W "$PROFILE" || true
    fi
    ;;
  remove|purge)
    # the profile file is already removed by dpkg; unload it by name
    if command -v apparmor_parser >/dev/null 2>&1 && [ -d /sys/kernel/security/apparmor/profiles ] \
      && grep -q '^cfa4-studio-host ' /sys/kernel/security/apparmor/profiles 2>/dev/null; then
      printf 'profile cfa4-studio-host /usr/bin/cfa4-studio-host { }\n' | apparmor_parser -R || true
    fi
    ;;
esac
exit 0
