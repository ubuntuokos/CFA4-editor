// SPDX-License-Identifier: GPL-3.0-or-later
// CFA4-DECKLINK-001 F1b.1: the C++ side of the shim. Internal; the public surface is
// cfa4_decklink_shim.h.
#ifndef CFA4_DECKLINK_SHIM_INTERNAL_H
#define CFA4_DECKLINK_SHIM_INTERNAL_H

#include <cstdint>
#include <cstring>
#include <deque>
#include <memory>
#include <mutex>
#include <vector>

#include "cfa4_decklink_shim.h"

namespace cfa4 {

// Copies `src` into a fixed buffer, always NUL-terminated, truncated (never overflowing).
template <size_t N>
inline void copy_str(char (&dst)[N], const char *src) {
    size_t i = 0;
    if (src != nullptr) {
        for (; i + 1 < N && src[i] != '\0'; ++i) dst[i] = src[i];
    }
    dst[i] = '\0';
    // the rest is zeroed so a struct never carries stale bytes across the boundary
    for (++i; i < N; ++i) dst[i] = '\0';
}

// The bounded event queue. Driver threads push, the Rust side polls; push never blocks for
// long (one short mutex) and never fails: a full queue drops its oldest event and counts it.
class EventQueue {
public:
    void push(const cfa4_dl_event &ev) {
        std::lock_guard<std::mutex> lock(mu_);
        if (q_.size() >= CFA4_DL_EVENT_QUEUE) {
            q_.pop_front();
            ++lost_;
        }
        q_.push_back(ev);
    }
    bool pop(cfa4_dl_event &ev) {
        std::lock_guard<std::mutex> lock(mu_);
        if (q_.empty()) return false;
        ev = q_.front();
        q_.pop_front();
        return true;
    }
    uint64_t take_lost() {
        std::lock_guard<std::mutex> lock(mu_);
        uint64_t n = lost_;
        lost_ = 0;
        return n;
    }

private:
    std::mutex mu_;
    std::deque<cfa4_dl_event> q_;
    uint64_t lost_ = 0;
};

// What a backend does. Exactly one backend is compiled in (backend_null.cpp, fake_backend.cpp
// or sdk_backend.cpp, chosen by build.rs) and make_backend returns it.
class Backend {
public:
    virtual ~Backend() {}
    // Loads the vendor library; fills `info` (status, api version, message).
    virtual void open(cfa4_dl_info &info) = 0;
    virtual cfa4_dl_status enumerate(std::vector<cfa4_dl_device> &out) = 0;
};

std::unique_ptr<Backend> make_backend(EventQueue &events);

}  // namespace cfa4

#endif
