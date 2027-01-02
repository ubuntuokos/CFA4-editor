/* SPDX-License-Identifier: GPL-3.0-or-later
 *
 * CFA4-DECKLINK-001 F1b.1 (ADR 0019): the C ABI between the Rust binding (`cfa4-decklink::ffi`)
 * and the C++ layer that talks to the Blackmagic Desktop Video SDK.
 *
 * Rules of this boundary (plan 5.4):
 *  - only `extern "C"` functions and plain-data structs cross it; no C++ type, no exception, no
 *    COM pointer and no callback into Rust;
 *  - the SDK's callbacks (threads of the driver) put events into a bounded queue here, and the
 *    Rust side polls it; a full queue drops the oldest event and counts it;
 *  - every function returns a status; a C++ exception is caught at the boundary and becomes
 *    CFA4_DL_FAILED;
 *  - strings are NUL-terminated, truncated to their buffer; none is owned by the caller.
 *
 * Any change of a struct or a constant bumps CFA4_DL_ABI_VERSION; the Rust side checks it and
 * compares sizes and offsets with cfa4_dl_abi_table (an ABI test, not a guess).
 */
#ifndef CFA4_DECKLINK_SHIM_H
#define CFA4_DECKLINK_SHIM_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define CFA4_DL_ABI_VERSION 1u

#define CFA4_DL_ID_LEN 64
#define CFA4_DL_NAME_LEN 128
#define CFA4_DL_VERSION_LEN 32
#define CFA4_DL_MESSAGE_LEN 256
#define CFA4_DL_EVENT_QUEUE 256u

typedef enum cfa4_dl_status {
    CFA4_DL_OK = 0,
    CFA4_DL_NOT_INSTALLED = 1, /* the vendor library is missing, or this build has no SDK */
    CFA4_DL_FAILED = 2,
    CFA4_DL_BAD_ARG = 3,
    CFA4_DL_NOT_FOUND = 4,
    CFA4_DL_BUSY = 5
} cfa4_dl_status;

/* Device capability flags (cfa4_dl_device.flags). */
enum {
    CFA4_DL_CAN_CAPTURE = 1u << 0,
    CFA4_DL_CAN_PLAYBACK = 1u << 1,
    CFA4_DL_HAS_REFERENCE_INPUT = 1u << 2,
    CFA4_DL_INTERNAL_KEYING = 1u << 3,
    CFA4_DL_EXTERNAL_KEYING = 1u << 4,
    CFA4_DL_HDR_METADATA = 1u << 5,
    CFA4_DL_BUSY_CAPTURE = 1u << 6,  /* another process captures on it */
    CFA4_DL_BUSY_PLAYBACK = 1u << 7  /* another process plays out on it */
};

/* Connection bit masks (cfa4_dl_device.input_connections / output_connections): the SDK's
 * BMDVideoConnection values, passed through. */
enum {
    CFA4_DL_CONN_SDI = 1u << 0,
    CFA4_DL_CONN_HDMI = 1u << 1,
    CFA4_DL_CONN_OPTICAL_SDI = 1u << 2,
    CFA4_DL_CONN_COMPONENT = 1u << 3,
    CFA4_DL_CONN_COMPOSITE = 1u << 4,
    CFA4_DL_CONN_SVIDEO = 1u << 5
};

typedef struct cfa4_dl_info {
    uint32_t abi_version;
    int32_t status; /* cfa4_dl_status */
    char api_version[CFA4_DL_VERSION_LEN]; /* Desktop Video API version, e.g. "15.3.0" */
    char message[CFA4_DL_MESSAGE_LEN];     /* why not, or the install hint (for people) */
} cfa4_dl_info;

typedef struct cfa4_dl_device {
    char persistent_id[CFA4_DL_ID_LEN]; /* survives a re-plug and a restart; not a bus address */
    char display_name[CFA4_DL_NAME_LEN];
    char model_name[CFA4_DL_NAME_LEN];
    uint32_t flags;
    uint32_t input_connections;
    uint32_t output_connections;
    uint32_t max_audio_channels;
    uint32_t profile_id; /* the active device profile (FourCC), 0 when the card has none */
    uint32_t reserved;
} cfa4_dl_device;

typedef enum cfa4_dl_event_kind {
    CFA4_DL_EV_NONE = 0,
    CFA4_DL_EV_DEVICE_ADDED = 1,
    CFA4_DL_EV_DEVICE_REMOVED = 2,
    CFA4_DL_EV_SIGNAL_LOST = 3,
    CFA4_DL_EV_SIGNAL_RESTORED = 4,
    CFA4_DL_EV_FORMAT_CHANGED = 5, /* width, height, rate, interlaced are set */
    CFA4_DL_EV_FRAMES_DROPPED = 6, /* count frames were lost */
    CFA4_DL_EV_DEVICE_BUSY = 7     /* another process took the device */
} cfa4_dl_event_kind;

typedef struct cfa4_dl_event {
    uint32_t kind; /* cfa4_dl_event_kind */
    uint32_t width;
    uint32_t height;
    uint32_t rate_num;
    uint32_t rate_den;
    uint32_t interlaced;
    uint64_t count;
    char persistent_id[CFA4_DL_ID_LEN];
} cfa4_dl_event;

typedef struct cfa4_dl_ctx cfa4_dl_ctx; /* opaque */

/* Loads the vendor library (dlopen, at run time) and opens the context. On NOT_INSTALLED the
 * context is still returned (so `info` can be shown) but lists no device. *out is NULL only
 * for FAILED with no memory. */
cfa4_dl_status cfa4_dl_create(cfa4_dl_ctx **out, cfa4_dl_info *info);

/* Fills up to `capacity` entries; *count is the number of devices found (it may exceed
 * `capacity`, the extra ones are not written). */
cfa4_dl_status cfa4_dl_enumerate(cfa4_dl_ctx *ctx, cfa4_dl_device *out, uint32_t capacity, uint32_t *count);

/* Pops the oldest event; returns 1 and fills *ev, or 0 when the queue is empty. */
int32_t cfa4_dl_poll_event(cfa4_dl_ctx *ctx, cfa4_dl_event *ev);

/* Events dropped because the queue was full, since the last call (resets the counter). */
uint64_t cfa4_dl_take_lost_events(cfa4_dl_ctx *ctx);

void cfa4_dl_destroy(cfa4_dl_ctx *ctx);

/* ABI check: writes { abi_version, sizeof/offsetof pairs... } as uint32 values; returns the
 * number written (at most `capacity`). The order is fixed in shim.cpp and mirrored by the Rust
 * ABI test. */
uint32_t cfa4_dl_abi_table(uint32_t *out, uint32_t capacity);

#ifdef CFA4_DL_FAKE
/* Test backend only (feature `fake`): a scripted device list and event source, no SDK. */
void cfa4_dl_fake_reset(void);
void cfa4_dl_fake_set_installed(int32_t installed);
void cfa4_dl_fake_add_device(const cfa4_dl_device *dev);
void cfa4_dl_fake_push_event(const cfa4_dl_event *ev); /* to every open context's queue */
#endif

#ifdef __cplusplus
}
#endif

#endif
