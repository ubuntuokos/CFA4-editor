// SPDX-License-Identifier: GPL-3.0-or-later
// CFA4-DECKLINK-001 F1b.1/F1b.8: a scripted backend for tests (cargo feature `fake`): a device list
// and an event source with no SDK and no hardware, so the whole path from the C ABI to the
// Rust `DeviceProvider` runs in CI.
#include <algorithm>

#include "shim_internal.h"

namespace cfa4 {
namespace {

std::mutex g_mu;
std::vector<cfa4_dl_device> g_devices;
std::vector<EventQueue *> g_queues;
bool g_installed = true;

class FakeBackend : public Backend {
public:
    explicit FakeBackend(EventQueue &q) : q_(q) {
        std::lock_guard<std::mutex> lock(g_mu);
        g_queues.push_back(&q_);
    }
    ~FakeBackend() override {
        std::lock_guard<std::mutex> lock(g_mu);
        g_queues.erase(std::remove(g_queues.begin(), g_queues.end(), &q_), g_queues.end());
    }
    void open(cfa4_dl_info &info) override {
        std::lock_guard<std::mutex> lock(g_mu);
        if (!g_installed) {
            info.status = CFA4_DL_NOT_INSTALLED;
            copy_str(info.message, "Desktop Video is not installed (fake)");
            return;
        }
        info.status = CFA4_DL_OK;
        copy_str(info.api_version, "15.3.0");
    }
    cfa4_dl_status enumerate(std::vector<cfa4_dl_device> &out) override {
        std::lock_guard<std::mutex> lock(g_mu);
        out = g_devices;
        return CFA4_DL_OK;
    }

private:
    EventQueue &q_;
};

}  // namespace

std::unique_ptr<Backend> make_backend(EventQueue &q) { return std::unique_ptr<Backend>(new FakeBackend(q)); }

}  // namespace cfa4

extern "C" {

void cfa4_dl_fake_reset(void) {
    std::lock_guard<std::mutex> lock(cfa4::g_mu);
    cfa4::g_devices.clear();
    cfa4::g_installed = true;
}

void cfa4_dl_fake_set_installed(int32_t installed) {
    std::lock_guard<std::mutex> lock(cfa4::g_mu);
    cfa4::g_installed = installed != 0;
}

void cfa4_dl_fake_add_device(const cfa4_dl_device *dev) {
    if (dev == nullptr) return;
    std::lock_guard<std::mutex> lock(cfa4::g_mu);
    cfa4::g_devices.push_back(*dev);
}

void cfa4_dl_fake_push_event(const cfa4_dl_event *ev) {
    if (ev == nullptr) return;
    std::lock_guard<std::mutex> lock(cfa4::g_mu);
    for (cfa4::EventQueue *q : cfa4::g_queues) q->push(*ev);
}

}  // extern "C"
