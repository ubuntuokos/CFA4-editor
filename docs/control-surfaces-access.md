# Control surfaces: device access and packaging (AC-12)

Plan: CFA4-HW-CONTROL-SURFACES-001 FINAL 1.1, §5.5, AC-12. Decks (AJAZZ / MiraBox and the other
adapter families) are HID devices; a normal user may open their `hidraw` node only through a udev rule.

## The rule files

| File | Covers | Made by |
|---|---|---|
| `packaging/linux/70-cfa4-surfaces.rules` | Contour ShuttlePRO / ShuttleXpress (vendor `0b33`), evdev mice | by hand (CONTROL-SURFACE-001) |
| `packaging/linux/71-cfa4-deck-adapters.rules` | decks with a built adapter, listed by VID/PID | `cfa4-cli surfaces --udev-rules` from the catalogue |

`71-…` carries `TAG+="uaccess"` only: the logged-in seat may open the node. There is no `MODE="0666"`,
no group and no vendor-wide match (vendor `0300` is not one maker's alone). `uaccess` works in an
active local session, not over SSH. A new catalogue model with USB ids changes the generated file in the
same commit; a test compares the two.

## By package format

| Format | Rule installed? | What to do |
|---|---|---|
| `.deb` | yes, `/usr/lib/udev/rules.d/` (0644); `postinst` reloads udev | plug the device in again |
| AppImage, tarball | no (no root at install) | copy the rule from the Controllers page or from the archive to `/etc/udev/rules.d/`, reload udev, plug the device in again |
| Flatpak | no | install the rule on the host; the manifest does not ask for `--device=all` (the only way to reach `hidraw`) |

A Flatpak user who accepts the wider permission can run
`flatpak override --user --device=all io.github.ubuntuokos.cfa4`. It gives the app access to all
devices, so it is not the default.

Without access the adapter reports `permission_denied`; the message tells the user to plug the device in
again and, for a package that is not the `.deb`, to open the Controllers page.

## Installing the rule from CFA4 (AppImage, tarball)

`cfa4-system-helper` has one more component, `deck-udev-rule` (AC-12, AC-09). It is not on the Settings
root page; the Controllers page uses it. The same path as for the other components applies: check, plan
(shown to the user with the exact file content), approval in the CFA4 window, `pkexec` password, run.

- It writes one file, `/etc/udev/rules.d/71-cfa4-deck-adapters.rules`, mode 0644, atomically. The content is
  fixed in the helper at build time (the generated file above); the caller gives neither a path nor a content.
- Then it runs `udevadm control --reload-rules` and `udevadm trigger --subsystem-match=hidraw --action=add`.
- It writes nothing when the `.deb` already provides the file, and never touches a file at that path that
  is not CFA4's own (no generated header) or that is a link.
- `disable` removes the file and reloads udev. Only CFA4's own file is removed.
- If the approval dialog or the password prompt is refused, the helper never runs, so no file appears in
  `/etc/udev/rules.d` (AC-09).

## The Controllers page (Qt, plan §6.1 tab 2, AC-12, AC-13)

Settings ▸ Hardware & Devices ▸ Controller Devices ▸ **Connected devices** lists what `surface.devices`
reports (name, state) and, for a device or an adapter family that reports a problem, the sentence and the
action of its error code in the user's language (`HINTS` in `python/cfa4_qt/panels/settings_surfaces_access.py`
equals `ErrorCode::hint`; `test_qt_surface_i18n.py` keeps them equal and translated). Under the list,
**Device access** is the `deck-udev-rule` component: Check, Plan… (shows the exact file), Apply… (only the
plan on screen, then the `pkexec` password), Undo… (`disable`). Without the installer (no `pkexec`, helper or
polkit action: a Flatpak, a developer build) the page says so and names the file to copy by hand. The engine
reaches this component with `system.components {component: "deck-udev-rule"}`, `system.plan`, `system.apply`
and `system.disable`; the Settings root page does not list it.
