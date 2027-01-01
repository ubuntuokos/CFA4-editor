//! CFA4's own base brushes (K2.3), in the `.myb` format. No pressure curves on size or opacity:
//! the caller's pressure switches decide that.

/// `(id, preset)`.
pub const PRESETS: [(&str, &str); 4] = [
    (
        "pen",
        r#"{"version":3,"settings":{"radius_logarithmic":{"base_value":1.6},"hardness":{"base_value":0.95},"opaque":{"base_value":1.0},"dabs_per_actual_radius":{"base_value":5.0}}}"#,
    ),
    (
        "pencil",
        r#"{"version":3,"settings":{"radius_logarithmic":{"base_value":1.1},"hardness":{"base_value":0.45},"opaque":{"base_value":0.55},"dabs_per_actual_radius":{"base_value":3.0},"radius_by_random":{"base_value":0.12},"offset_by_random":{"base_value":0.12}}}"#,
    ),
    (
        "airbrush",
        r#"{"version":3,"settings":{"radius_logarithmic":{"base_value":3.0},"hardness":{"base_value":0.05},"opaque":{"base_value":0.12},"dabs_per_actual_radius":{"base_value":4.0},"dabs_per_second":{"base_value":20.0}}}"#,
    ),
    (
        "wet",
        r#"{"version":3,"settings":{"radius_logarithmic":{"base_value":2.7},"hardness":{"base_value":0.25},"opaque":{"base_value":0.3},"dabs_per_actual_radius":{"base_value":3.0}}}"#,
    ),
];

/// The built-in preset of that id.
pub fn preset(id: &str) -> Option<&'static str> {
    PRESETS.iter().find(|(i, _)| *i == id).map(|(_, p)| *p)
}
