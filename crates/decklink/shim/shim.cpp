// SPDX-License-Identifier: GPL-3.0-or-later
// CFA4-DECKLINK-001 F1b.1: the extern "C" surface. No exception leaves these functions.
#include <cstddef>
#include <new>

#include "shim_internal.h"

struct cfa4_dl_ctx {
    cfa4::EventQueue events;
    std::unique_ptr<cfa4::Backend> backend;
    bool usable = false;
};

extern "C" {

cfa4_dl_status cfa4_dl_create(cfa4_dl_ctx **out, cfa4_dl_info *info) {
    if (out == nullptr || info == nullptr) return CFA4_DL_BAD_ARG;
    *out = nullptr;
    std::memset(info, 0, sizeof *info);
    info->abi_version = CFA4_DL_ABI_VERSION;
    try {
        std::unique_ptr<cfa4_dl_ctx> ctx(new cfa4_dl_ctx());
        ctx->backend = cfa4::make_backend(ctx->events);
        if (!ctx->backend) {
            info->status = CFA4_DL_FAILED;
            cfa4::copy_str(info->message, "no backend");
            return CFA4_DL_FAILED;
        }
        ctx->backend->open(*info);
        ctx->usable = info->status == CFA4_DL_OK;
        *out = ctx.release();
        return static_cast<cfa4_dl_status>(info->status);
    } catch (const std::bad_alloc &) {
        info->status = CFA4_DL_FAILED;
        cfa4::copy_str(info->message, "out of memory");
        return CFA4_DL_FAILED;
    } catch (...) {
        info->status = CFA4_DL_FAILED;
        cfa4::copy_str(info->message, "the DeckLink layer threw an exception");
        return CFA4_DL_FAILED;
    }
}

cfa4_dl_status cfa4_dl_enumerate(cfa4_dl_ctx *ctx, cfa4_dl_device *out, uint32_t capacity, uint32_t *count) {
    if (ctx == nullptr || count == nullptr || (out == nullptr && capacity != 0)) return CFA4_DL_BAD_ARG;
    *count = 0;
    if (!ctx->usable) return CFA4_DL_OK;  // no library: an empty list, not an error
    try {
        std::vector<cfa4_dl_device> found;
        cfa4_dl_status st = ctx->backend->enumerate(found);
        if (st != CFA4_DL_OK) return st;
        *count = static_cast<uint32_t>(found.size());
        for (uint32_t i = 0; i < capacity && i < found.size(); ++i) out[i] = found[i];
        return CFA4_DL_OK;
    } catch (...) {
        return CFA4_DL_FAILED;
    }
}

int32_t cfa4_dl_poll_event(cfa4_dl_ctx *ctx, cfa4_dl_event *ev) {
    if (ctx == nullptr || ev == nullptr) return 0;
    try {
        return ctx->events.pop(*ev) ? 1 : 0;
    } catch (...) {
        return 0;
    }
}

uint64_t cfa4_dl_take_lost_events(cfa4_dl_ctx *ctx) {
    if (ctx == nullptr) return 0;
    try {
        return ctx->events.take_lost();
    } catch (...) {
        return 0;
    }
}

void cfa4_dl_destroy(cfa4_dl_ctx *ctx) {
    // the backend goes first: its driver callbacks must stop before the queue they push into
    // is destroyed
    try {
        delete ctx;
    } catch (...) {
    }
}

uint32_t cfa4_dl_abi_table(uint32_t *out, uint32_t capacity) {
    const uint32_t table[] = {
        CFA4_DL_ABI_VERSION,
        static_cast<uint32_t>(sizeof(cfa4_dl_info)),
        static_cast<uint32_t>(offsetof(cfa4_dl_info, status)),
        static_cast<uint32_t>(offsetof(cfa4_dl_info, api_version)),
        static_cast<uint32_t>(offsetof(cfa4_dl_info, message)),
        static_cast<uint32_t>(sizeof(cfa4_dl_device)),
        static_cast<uint32_t>(offsetof(cfa4_dl_device, display_name)),
        static_cast<uint32_t>(offsetof(cfa4_dl_device, model_name)),
        static_cast<uint32_t>(offsetof(cfa4_dl_device, flags)),
        static_cast<uint32_t>(offsetof(cfa4_dl_device, input_connections)),
        static_cast<uint32_t>(offsetof(cfa4_dl_device, output_connections)),
        static_cast<uint32_t>(offsetof(cfa4_dl_device, max_audio_channels)),
        static_cast<uint32_t>(offsetof(cfa4_dl_device, profile_id)),
        static_cast<uint32_t>(sizeof(cfa4_dl_event)),
        static_cast<uint32_t>(offsetof(cfa4_dl_event, width)),
        static_cast<uint32_t>(offsetof(cfa4_dl_event, count)),
        static_cast<uint32_t>(offsetof(cfa4_dl_event, persistent_id)),
    };
    const uint32_t n = static_cast<uint32_t>(sizeof table / sizeof table[0]);
    if (out == nullptr) return n;
    uint32_t written = 0;
    for (; written < n && written < capacity; ++written) out[written] = table[written];
    return written;
}

}  // extern "C"
