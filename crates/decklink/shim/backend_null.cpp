// SPDX-License-Identifier: GPL-3.0-or-later
// CFA4-DECKLINK-001 F1b.1: the backend of a build without the DeckLink SDK (the default: the
// workspace builds with no vendor header). It reports "not installed" and lists nothing.
#include "shim_internal.h"

namespace cfa4 {
namespace {

class NullBackend : public Backend {
public:
    void open(cfa4_dl_info &info) override {
        info.status = CFA4_DL_NOT_INSTALLED;
        copy_str(info.message,
                 "this CFA4 build has no DeckLink support (build cfa4-decklink with the `decklink` "
                 "feature and CFA4_DECKLINK_SDK_DIR pointing at the Desktop Video SDK)");
    }
    cfa4_dl_status enumerate(std::vector<cfa4_dl_device> &) override { return CFA4_DL_OK; }
};

}  // namespace

std::unique_ptr<Backend> make_backend(EventQueue &) { return std::unique_ptr<Backend>(new NullBackend()); }

}  // namespace cfa4
