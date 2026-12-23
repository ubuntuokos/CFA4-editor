# Drawing tablet drivers: research catalog and manual setup guide

Source: CFA4-DIGITAL-DRAWING-001 (CFA4-Plans), phase D1. This page is a **research note, not a support list**.
CFA4 installs, downloads and redistributes no driver. The data is in
`python/cfa4_qt/data/drawing_tablets/catalog.json` (schema `catalog.schema.json`, loader
`python/cfa4_qt/drawing_tablet_catalog.py`, tests `python/tests/test_drawing_tablet_catalog.py`).
Evidence date: 2026-12-22. A result without evidence is `NOT_RUN`, never `PASS`.

## 1. Order of preference

1. Keep the working distribution driver (kernel HID/Wacom, libinput). If the pen already moves the cursor
   and reports pressure, do not install a second driver.
2. A supported Ubuntu package.
3. The vendor's official package, only after reading its terms yourself.
4. A community driver (OpenTabletDriver, DIGImend): only with a stated reason, and never next to another
   driver for the same tablet.

## 2. Components (R8.1–R8.7 per component)

Status codes: PASS, PARTIAL, FAIL, BLOCKER, NOT_RUN. R8.2 (technical integration), R8.5 (performance) and R8.6
(security and data handling) are `NOT_RUN` for every component: nothing is integrated, run or measured. R8.7
(acceptance) is the owner's decision.

| Component | Role | Licence (as read) | Ubuntu 26.04 package | R8.1 | R8.3 | R8.4 |
|---|---|---|---|---|---|---|
| libwacom | device database, not a driver | MIT-style (COPYING read) | `libwacom-bin` 2.18.0-1 | PASS | PARTIAL | PARTIAL |
| input-wacom | kernel driver backport | GPL-2.0 (page) | none | PASS | PARTIAL | NOT_RUN |
| xf86-input-wacom | X.Org driver, X11 only | not stated on the page | `xserver-xorg-input-wacom` 1:1.2.3-1ubuntu2 (universe) | PASS | NOT_RUN | PARTIAL |
| DIGImend | out-of-tree kernel modules | GPL-2.0 (page) | none | PASS | PARTIAL | NOT_RUN |
| OpenTabletDriver | user-space daemon | LGPL-3.0 (page) | none (.deb from the project) | PASS | PARTIAL | NOT_RUN |
| XPPen Linux driver | vendor package | terms unread | none | PASS | BLOCKER | NOT_RUN |
| Huion Linux driver | vendor package | terms unread | none | NOT_RUN | BLOCKER | NOT_RUN |

`PARTIAL` licence rows: the licence name comes from the project page; the exact SPDX variant (for example
`-only` or `-or-later`) was not confirmed. No code of any component enters CFA4 (R3.2, R3.4), so no entry is
added to the borrowed-code register. The GitHub project pages were read with a web fetch, not cloned.

Open evidence (not closed in D1): XPPen and Huion terms and Ubuntu 26.04 / Wayland statements; the OpenTabletDriver
release date (v0.6.8.1 is marked latest, the year was not shown); DIGImend on current kernels; every concrete
model, revision and USB VID/PID (the three model families in the catalog are research priorities with unknown
VID/PID); every physical test.

## 3. Manual setup guide (nothing here is run by CFA4)

Commands below are standard tools named in the vendor or project guides and were **not run** while writing this page
(no tablet and no installation in D1). Check the output yourself.

1. **Is a tablet seen at all?** Connect it and move the pen. `lsusb` lists the USB device (vendor and product id).
   `libinput list-devices` shows the pen and pad devices the session received.
2. **Which session?** Wayland (GNOME, Budgie and others) uses libinput through the compositor; X11 sessions use
   XInput2, and `xserver-xorg-input-wacom` is relevant there only.
3. **Wacom tablets:** the Ubuntu kernel and libinput normally work without a vendor driver. Use the Ubuntu
   packages (`libwacom-bin` for diagnostics). The system settings of your desktop own pressure curve, buttons and
   display mapping.
4. **Huion, XPPen, others:** first check whether the pen already works with the distribution driver. If not,
   open the vendor's or project's own page from the catalog, read its terms and the supported-system list for your
   exact model, and follow its guide. XPPen's guide installs a `.deb` with `dpkg`; it names no Ubuntu release.
5. **Do not mix drivers:** keep one path per tablet. OpenTabletDriver's guide says other drivers may have to be
   unloaded first (for example `hid_uclogic`, `hid_digimend_uclogic`, `wacom` on Arch); on Ubuntu follow its own
   guide. DIGImend modules need a signed module under Secure Boot.
6. **Undo:** remove what you installed with the same tool (`apt remove`, the vendor uninstaller) and reboot. CFA4
   keeps no installation state.
7. **After any change:** open Settings ▸ Hardware & Devices ▸ Drawing Tablets and press the refresh button;
   hardware physically tested (phase D3) is the only thing that moves a model to `PHYSICALLY_TESTED_PASS`.

## 4. Catalog rules

* The catalog is data: no model is invented. Unknown values are `null` or `unknown`.
* The loader treats every field as hostile (R2.4): unknown fields, over-long text, duplicate ids, non-https URLs,
  an `allowed` redistribution, a claim without evidence or a `PHYSICALLY_TESTED_PASS` without a passed physical test
  raise `CatalogError`; the GUI keeps running.
* Updating an entry means a new `catalogVersion`, a new `checked` date and a source for each changed fact.
