// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2027 CFA4 contributors
//
// CFA4 ScreenXizer, cubemap (mpv / libplacebo user shader).
//
// Spreads a normal picture over three screens in a box-shaped room: the main screen in front and
// the two side screens on the side walls, at right angles to it. The output frame is the left
// side screen, the main screen and the right side screen, `side_width` of the frame each side.
// The main screen shows the middle `main_source` share of the picture at its own scale. On the
// side walls the picture continues the main screen's plane as seen from the seat, so a straight
// line does not bend at the corners.
//
// Geometry, in main-screen half-widths: the main screen spans -1..1, the seat is `seat_distance`
// (h) in front of its middle, and a side wall runs from the corner towards the seat with the
// pixel density of the main screen, so its length is L = 2 * side_width / (1 - 2 * side_width).
// The wall point t from the corner lies on the seat's line of sight through x = h / (h - t) on
// the main screen's plane; x from 1 to h / (h - L) maps linearly onto the picture's remaining
// edge. L is held below 0.95 * h so the far end of a wall never reaches the seat's side (the
// mapping would run off to infinity). Play it with the output aspect of the whole screen row,
// for example `--video-aspect-override=48:9` for three 16:9 screens.
// Clean-room CFA4 code, see README.md.

//!PARAM side_width
//!DESC Width of one side screen, share of the output frame
//!TYPE float
//!MINIMUM 0.0
//!MAXIMUM 0.45
0.3333

//!PARAM main_source
//!DESC Share of the picture width shown on the main screen
//!TYPE float
//!MINIMUM 0.2
//!MAXIMUM 1.0
0.8

//!PARAM seat_distance
//!DESC Distance of the seat from the main screen, in main-screen half-widths
//!TYPE float
//!MINIMUM 0.5
//!MAXIMUM 10.0
3.0

//!HOOK MAIN
//!BIND HOOKED
//!DESC CFA4 ScreenXizer (cubemap)

vec4 hook() {
    vec2 pos = HOOKED_pos;
    float s = clamp(side_width, 0.0, 0.45);
    float k = clamp(main_source, 0.0, 1.0);
    float h = clamp(seat_distance, 0.5, 10.0);
    float x = pos.x;
    float src;
    if (s <= 0.0 || (x >= s && x <= 1.0 - s)) {
        src = 0.5 + (x - 0.5) / (1.0 - 2.0 * s) * k;
    } else {
        float L = min(2.0 * s / (1.0 - 2.0 * s), 0.95 * h);
        // 0 at the corner, 1 at the far end of the side wall
        float q = clamp(x < s ? (s - x) / s : (x - (1.0 - s)) / s, 0.0, 1.0);
        // (h / (h - qL) - 1) / (h / (h - L) - 1): the projected position, 0..1 over the edge;
        // h - qL >= 0.05 h, and the form has no division by L (L = 0 gives g = q)
        float g = q * (h - L) / (h - q * L);
        float d = 0.5 * k + 0.5 * (1.0 - k) * g;
        src = x < s ? 0.5 - d : 0.5 + d;
    }
    return HOOKED_tex(vec2(src, pos.y));
}
