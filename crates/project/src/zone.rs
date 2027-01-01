//! Zones and lines on a sequence's picture (CFA4-SPATIAL-MOTION-INTELLIGENCE-001, SMI-4).
//!
//! A [`Zone`] is an area or a directed line in sequence frame pixels. The analysis reports when a
//! tracked object enters, leaves or stays in an area and when it crosses a line. Zones are project
//! data; they are guides and never part of the rendered picture.
//!
//! A zone read from a file is hostile: [`Zone`] validates on deserialization, so a value that came
//! from a file keeps every limit below.

use cfa4_geom::Vec2;
use serde::{Deserialize, Serialize};

/// Most zones and lines in one sequence.
pub const MAX_ZONES: usize = 256;
/// Most corner points of one area.
pub const MAX_ZONE_POINTS: usize = 1024;
/// Longest zone name in bytes.
pub const MAX_ZONE_NAME: usize = 256;
/// Largest coordinate, in frame pixels. Areas may reach outside the frame.
pub const MAX_ZONE_COORDINATE: f64 = 1.0e7;

/// The zone's id, unique within the sequence (it comes from `Project::alloc_id`; a copied sequence keeps it).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ZoneId(pub u64);

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ZoneError {
    #[error("the zone name is empty, longer than {MAX_ZONE_NAME} bytes or has control characters")]
    Name,
    #[error("an area has 3 to {MAX_ZONE_POINTS} points, not {0}")]
    PointCount(usize),
    #[error("a zone coordinate is not finite or is out of range")]
    Coordinate,
    #[error("the two ends of a line are the same point")]
    EmptyLine,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum ZoneShape {
    /// Closed by itself; the edge counts as inside.
    Area { points: Vec<Vec2> },
    /// Has a direction: looking from `from` to `to`, a crossing goes left to right or right to left.
    Line { from: Vec2, to: Vec2 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "ZoneRaw")]
pub struct Zone {
    pub id: ZoneId,
    pub name: String,
    pub shape: ZoneShape,
}

#[derive(Deserialize)]
struct ZoneRaw {
    id: ZoneId,
    name: String,
    shape: ZoneShape,
}

impl TryFrom<ZoneRaw> for Zone {
    type Error = ZoneError;
    fn try_from(raw: ZoneRaw) -> Result<Self, ZoneError> {
        let zone = Zone { id: raw.id, name: raw.name, shape: raw.shape };
        zone.validate()?;
        Ok(zone)
    }
}

impl Zone {
    pub fn validate(&self) -> Result<(), ZoneError> {
        if self.name.trim().is_empty() || self.name.len() > MAX_ZONE_NAME || self.name.chars().any(char::is_control) {
            return Err(ZoneError::Name);
        }
        self.shape.validate()
    }
}

impl ZoneShape {
    pub fn validate(&self) -> Result<(), ZoneError> {
        let in_range = |p: &Vec2| [p.x, p.y].iter().all(|v| v.is_finite() && v.abs() <= MAX_ZONE_COORDINATE);
        let ok = match self {
            ZoneShape::Area { points } if !(3..=MAX_ZONE_POINTS).contains(&points.len()) => return Err(ZoneError::PointCount(points.len())),
            ZoneShape::Area { points } => points.iter().all(in_range),
            ZoneShape::Line { from, to } if from == to => return Err(ZoneError::EmptyLine),
            ZoneShape::Line { from, to } => in_range(from) && in_range(to),
        };
        if ok { Ok(()) } else { Err(ZoneError::Coordinate) }
    }
}

/// The rules for a sequence's whole list: the count and unique ids.
pub(crate) fn check_list(zones: &[Zone]) -> Result<(), String> {
    if zones.len() > MAX_ZONES {
        return Err(format!("a sequence holds at most {MAX_ZONES} zones"));
    }
    let mut ids = std::collections::BTreeSet::new();
    for z in zones {
        z.validate().map_err(|e| e.to_string())?;
        if !ids.insert(z.id) {
            return Err(format!("zone id {} is used twice", z.id.0));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(points: usize) -> Zone {
        let points = (0..points).map(|i| Vec2::new(i as f64, (i * i) as f64)).collect();
        Zone { id: ZoneId(7), name: "Door".into(), shape: ZoneShape::Area { points } }
    }

    #[test]
    fn a_zone_survives_json_unchanged() {
        let line = Zone { id: ZoneId(8), name: "Gate".into(), shape: ZoneShape::Line { from: Vec2::new(0.1, 2.0), to: Vec2::new(-3.0, 1e6) } };
        for z in [area(3), area(MAX_ZONE_POINTS), line] {
            let text = serde_json::to_string(&z).unwrap();
            assert_eq!(serde_json::from_str::<Zone>(&text).unwrap(), z);
        }
    }

    #[test]
    fn bad_zones_are_refused_when_read() {
        let with = |name: &str, shape: ZoneShape| Zone { id: ZoneId(1), name: name.into(), shape };
        let p = Vec2::new(1.0, 1.0);
        for z in [
            area(2),
            area(MAX_ZONE_POINTS + 1),
            with(" ", area(3).shape),
            with("a\nb", area(3).shape),
            with(&"x".repeat(MAX_ZONE_NAME + 1), area(3).shape),
            with("same", ZoneShape::Line { from: p, to: p }),
            with("far", ZoneShape::Line { from: p, to: Vec2::new(1.1e7, 0.0) }),
        ] {
            assert!(z.validate().is_err(), "{z:?}");
            assert!(serde_json::from_str::<Zone>(&serde_json::to_string(&z).unwrap()).is_err());
        }
        assert_eq!(with("nan", ZoneShape::Line { from: p, to: Vec2::new(f64::NAN, 0.0) }).validate(), Err(ZoneError::Coordinate));
    }

    #[test]
    fn a_list_needs_unique_ids_and_a_bounded_count() {
        assert!(check_list(&[area(3), area(3)]).is_err());
        let many = |n: usize| (0..n).map(|i| Zone { id: ZoneId(i as u64), ..area(3) }).collect::<Vec<_>>();
        assert!(check_list(&many(MAX_ZONES)).is_ok());
        assert!(check_list(&many(MAX_ZONES + 1)).is_err());
    }
}
