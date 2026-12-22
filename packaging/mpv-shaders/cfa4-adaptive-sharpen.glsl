// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 CFA4 contributors
//
// CFA4 adaptive sharpen (mpv / libplacebo user shader).
//
// Contrast-adaptive sharpening for projection, for example 2K material on a 4K projector: each
// channel is sharpened with its four neighbours, less where the neighbourhood already spans much
// of the range, so edges neither ring nor clip. `limit` keeps every pixel inside its
// neighbourhood's own range. The same filter as the editor's Blur & Sharpen > Adaptive Sharpen.
// Clean-room CFA4 code, see README.md.

//!PARAM amount
//!DESC Strength, 1 = full (0 = off)
//!TYPE float
//!MINIMUM 0.0
//!MAXIMUM 4.0
1.0

//!PARAM limit
//!DESC Keep pixels inside their neighbourhood's range (0 = off, 1 = fully)
//!TYPE float
//!MINIMUM 0.0
//!MAXIMUM 1.0
0.0

//!HOOK MAIN
//!BIND HOOKED
//!DESC CFA4 adaptive sharpen

vec4 hook() {
    vec4 c = HOOKED_tex(HOOKED_pos);
    vec3 n = HOOKED_texOff(vec2(0.0, -1.0)).rgb;
    vec3 s = HOOKED_texOff(vec2(0.0, 1.0)).rgb;
    vec3 e = HOOKED_texOff(vec2(1.0, 0.0)).rgb;
    vec3 w = HOOKED_texOff(vec2(-1.0, 0.0)).rgb;
    vec3 lo = min(c.rgb, min(min(n, s), min(e, w)));
    vec3 hi = max(c.rgb, max(max(n, s), max(e, w)));
    // headroom before clipping, relative to the brightest tap: 0 at a hard edge, 1 in flat areas
    vec3 amp = sqrt(clamp(min(lo, 1.0 - hi) / max(hi, vec3(1e-4)), 0.0, 1.0));
    vec3 k = -0.2 * amp;
    vec3 sharp = (c.rgb + (n + s + e + w) * k) / (1.0 + 4.0 * k);
    vec3 o = c.rgb + (sharp - c.rgb) * amount;
    o = mix(o, clamp(o, lo, hi), limit);
    return vec4(clamp(o, 0.0, 1.0), c.a);
}
