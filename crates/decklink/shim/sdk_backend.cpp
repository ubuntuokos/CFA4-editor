// SPDX-License-Identifier: GPL-3.0-or-later
//
// CFA4-DECKLINK-001 F1b.1: the backend over the Blackmagic Desktop Video SDK (ADR 0019).
//
// Built only with the cargo feature `decklink` and CFA4_DECKLINK_SDK_DIR pointing at the
// locally downloaded SDK: its headers are not in this repository (docs/decklink.md 1.2) and the
// library is never linked. The SDK's own DeckLinkAPIDispatch.cpp, which build.rs compiles from
// that directory, loads libDeckLinkAPI.so with dlopen at the first call; without the library
// CreateDeckLinkIteratorInstance() returns NULL and this backend reports "not installed".
//
// Scope of F1b.1: load, enumerate, attributes, the active profile and the busy state. Hot-plug
// (IDeckLinkDiscovery), mode support and capture callbacks are F1b.4 and F1b.5 and need the
// reference card (plan D8).
//
// NOT COMPILED IN CI: no SDK header is available there. It was written from the SDK 15/16
// interface names and must be compiled against the real SDK on the reference machine before
// F1b.4 (docs/decklink.md 1.5, row 1).
#include <cstdio>
#include <cstdlib>

#include "DeckLinkAPI.h"
#include "shim_internal.h"

namespace cfa4 {
namespace {

// Owns one COM reference.
template <class T>
class Com {
public:
    Com() {}
    ~Com() { reset(); }
    Com(const Com &) = delete;
    Com &operator=(const Com &) = delete;
    T **out() {
        reset();
        return &p_;
    }
    T *get() const { return p_; }
    explicit operator bool() const { return p_ != nullptr; }
    T *operator->() const { return p_; }
    void reset() {
        if (p_ != nullptr) {
            p_->Release();
            p_ = nullptr;
        }
    }

private:
    T *p_ = nullptr;
};

bool attr_int(IDeckLinkProfileAttributes *a, BMDDeckLinkAttributeID id, int64_t &v) {
    return a != nullptr && a->GetInt(id, &v) == S_OK;
}

bool attr_flag(IDeckLinkProfileAttributes *a, BMDDeckLinkAttributeID id) {
    bool v = false;
    return a != nullptr && a->GetFlag(id, &v) == S_OK && v;
}

// The SDK returns strings it allocated; the caller frees them with free().
void take_string(const char *s, char *dst, size_t n) {
    if (s == nullptr) {
        if (n > 0) dst[0] = '\0';
        return;
    }
    size_t i = 0;
    for (; i + 1 < n && s[i] != '\0'; ++i) dst[i] = s[i];
    if (n > 0) dst[i] = '\0';
    std::free(const_cast<char *>(s));
}

// The FourCC of the device's active profile, 0 when it has none.
uint32_t active_profile(IDeckLink *dev) {
    Com<IDeckLinkProfileManager> mgr;
    if (dev->QueryInterface(IID_IDeckLinkProfileManager, reinterpret_cast<void **>(mgr.out())) != S_OK) return 0;
    Com<IDeckLinkProfileIterator> it;
    if (mgr->GetProfiles(it.out()) != S_OK || !it) return 0;
    for (;;) {
        Com<IDeckLinkProfile> profile;
        if (it->Next(profile.out()) != S_OK || !profile) return 0;
        bool active = false;
        if (profile->IsActive(&active) != S_OK || !active) continue;
        Com<IDeckLinkProfileAttributes> attrs;
        if (profile->QueryInterface(IID_IDeckLinkProfileAttributes, reinterpret_cast<void **>(attrs.out())) != S_OK) return 0;
        int64_t id = 0;
        return attr_int(attrs.get(), BMDDeckLinkProfileID, id) ? static_cast<uint32_t>(id) : 0;
    }
}

class SdkBackend : public Backend {
public:
    explicit SdkBackend(EventQueue &) {}

    void open(cfa4_dl_info &info) override {
        Com<IDeckLinkIterator> probe;
        *probe.out() = CreateDeckLinkIteratorInstance();
        if (!probe) {
            info.status = CFA4_DL_NOT_INSTALLED;
            copy_str(info.message,
                     "Blackmagic Desktop Video is not installed or its driver did not load: install "
                     "Desktop Video from blackmagicdesign.com/support (CFA4 does not ship it), then "
                     "restart CFA4");
            return;
        }
        info.status = CFA4_DL_OK;
        Com<IDeckLinkAPIInformation> api;
        *api.out() = CreateDeckLinkAPIInformationInstance();
        int64_t v = 0;
        if (api && api->GetInt(BMDDeckLinkAPIVersion, &v) == S_OK) {
            std::snprintf(info.api_version, sizeof info.api_version, "%d.%d.%d", static_cast<int>((v >> 24) & 0xff),
                          static_cast<int>((v >> 16) & 0xff), static_cast<int>((v >> 8) & 0xff));
        } else {
            copy_str(info.api_version, "unknown");
        }
    }

    cfa4_dl_status enumerate(std::vector<cfa4_dl_device> &out) override {
        Com<IDeckLinkIterator> it;
        *it.out() = CreateDeckLinkIteratorInstance();
        if (!it) return CFA4_DL_NOT_INSTALLED;
        for (;;) {
            Com<IDeckLink> dev;
            if (it->Next(dev.out()) != S_OK || !dev) break;
            cfa4_dl_device d;
            std::memset(&d, 0, sizeof d);
            Com<IDeckLinkProfileAttributes> attrs;
            if (dev->QueryInterface(IID_IDeckLinkProfileAttributes, reinterpret_cast<void **>(attrs.out())) != S_OK) continue;
            int64_t id = 0;
            if (!attr_int(attrs.get(), BMDDeckLinkPersistentID, id)) continue;  // no stable id: not offered
            std::snprintf(d.persistent_id, sizeof d.persistent_id, "%lld", static_cast<long long>(id));
            const char *name = nullptr;
            if (dev->GetDisplayName(&name) == S_OK) take_string(name, d.display_name, sizeof d.display_name);
            const char *model = nullptr;
            if (dev->GetModelName(&model) == S_OK) take_string(model, d.model_name, sizeof d.model_name);
            int64_t io = 0;
            if (attr_int(attrs.get(), BMDDeckLinkVideoIOSupport, io)) {
                if (io & bmdDeviceSupportsCapture) d.flags |= CFA4_DL_CAN_CAPTURE;
                if (io & bmdDeviceSupportsPlayback) d.flags |= CFA4_DL_CAN_PLAYBACK;
            }
            if (attr_flag(attrs.get(), BMDDeckLinkHasReferenceInput)) d.flags |= CFA4_DL_HAS_REFERENCE_INPUT;
            if (attr_flag(attrs.get(), BMDDeckLinkSupportsInternalKeying)) d.flags |= CFA4_DL_INTERNAL_KEYING;
            if (attr_flag(attrs.get(), BMDDeckLinkSupportsExternalKeying)) d.flags |= CFA4_DL_EXTERNAL_KEYING;
            if (attr_flag(attrs.get(), BMDDeckLinkSupportsHDRMetadata)) d.flags |= CFA4_DL_HDR_METADATA;
            int64_t n = 0;
            if (attr_int(attrs.get(), BMDDeckLinkVideoInputConnections, n)) d.input_connections = static_cast<uint32_t>(n);
            if (attr_int(attrs.get(), BMDDeckLinkVideoOutputConnections, n)) d.output_connections = static_cast<uint32_t>(n);
            if (attr_int(attrs.get(), BMDDeckLinkMaximumAudioChannels, n) && n > 0) d.max_audio_channels = static_cast<uint32_t>(n);
            d.profile_id = active_profile(dev.get());
            Com<IDeckLinkStatus> status;
            if (dev->QueryInterface(IID_IDeckLinkStatus, reinterpret_cast<void **>(status.out())) == S_OK) {
                int64_t busy = 0;
                if (status->GetInt(bmdDeckLinkStatusBusy, &busy) == S_OK) {
                    if (busy & bmdDeviceCaptureBusy) d.flags |= CFA4_DL_BUSY_CAPTURE;
                    if (busy & bmdDevicePlaybackBusy) d.flags |= CFA4_DL_BUSY_PLAYBACK;
                }
            }
            out.push_back(d);
        }
        return CFA4_DL_OK;
    }
};

}  // namespace

std::unique_ptr<Backend> make_backend(EventQueue &q) { return std::unique_ptr<Backend>(new SdkBackend(q)); }

}  // namespace cfa4
