//! Clip metadata from the text of `REDline --printMeta`.
//!
//! The exact layout of `--printMeta` has to be checked with a real clip on the reference machine
//! (docs/development/redline.md §6), so this parser is deliberately tolerant: it keeps every
//! `key: value` (or `key = value`) pair it finds, and every CSV table (a header line and the
//! rows under it), and looks fields up by a normalised key (lower case, letters and digits
//! only) against a list of names. Nothing is dropped, nothing panics on odd input.

/// What `--printMeta` said.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClipMeta {
    /// Every `key: value` pair, in order, with the original key text.
    pub pairs: Vec<(String, String)>,
    /// The CSV table, if the output had one: the header and the rows.
    pub table: Option<Table>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table {
    pub header: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_lowercase()).collect()
}

impl ClipMeta {
    pub fn parse(text: &str) -> ClipMeta {
        let mut m = ClipMeta::default();
        let mut table: Option<Table> = None;
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() {
                continue;
            }
            let commas = line.matches(',').count();
            if commas >= 2 && !line.contains(": ") {
                let cells: Vec<String> = line.split(',').map(|c| c.trim().to_string()).collect();
                match &mut table {
                    None => table = Some(Table { header: cells, rows: Vec::new() }),
                    Some(t) if cells.len() == t.header.len() => t.rows.push(cells),
                    Some(_) => {}
                }
                continue;
            }
            if let Some((k, v)) = line.split_once(':').or_else(|| line.split_once('=')) {
                let (k, v) = (k.trim(), v.trim());
                if !k.is_empty() && k.len() <= 80 {
                    m.pairs.push((k.to_string(), v.to_string()));
                }
            }
        }
        m.table = table.filter(|t| !t.rows.is_empty() || t.header.len() > 2);
        m
    }

    /// The first value whose normalised key is one of `names` (already normalised or not).
    pub fn get(&self, names: &[&str]) -> Option<&str> {
        let wanted: Vec<String> = names.iter().map(|n| norm(n)).collect();
        self.pairs.iter().find(|(k, v)| !v.is_empty() && wanted.contains(&norm(k))).map(|(_, v)| v.as_str())
    }

    /// A value of the first table row under the column `name`.
    pub fn column(&self, name: &str) -> Option<&str> {
        let t = self.table.as_ref()?;
        let i = t.header.iter().position(|h| norm(h) == norm(name))?;
        t.rows.first()?.get(i).map(String::as_str)
    }

    fn number(&self, names: &[&str]) -> Option<f64> {
        let v = self.get(names)?;
        let end = v.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).unwrap_or(v.len());
        v[..end].parse().ok()
    }

    pub fn width(&self) -> Option<u32> {
        self.number(&["Frame Width", "Width", "Image Width", "Horizontal Pixels"]).map(|v| v as u32)
    }
    pub fn height(&self) -> Option<u32> {
        self.number(&["Frame Height", "Height", "Image Height", "Vertical Pixels"]).map(|v| v as u32)
    }
    pub fn frame_rate(&self) -> Option<f64> {
        self.number(&["Frame Rate", "FPS", "Record Frame Rate", "Project Frame Rate"]).filter(|v| *v > 0.0)
    }
    pub fn frame_count(&self) -> Option<u64> {
        self.number(&["Total Frames", "Frame Count", "Number of Frames", "Clip Frames"]).filter(|v| *v >= 0.0).map(|v| v as u64)
    }
    pub fn timecode(&self) -> Option<&str> {
        self.get(&["Start Timecode", "Timecode Start", "Start TC", "Absolute TC", "Edge TC"])
    }
    pub fn reel(&self) -> Option<&str> {
        self.get(&["Reel ID", "Reel", "Reel Name", "Camera Reel"])
    }
    pub fn clip_name(&self) -> Option<&str> {
        self.get(&["Clip Name", "File Name", "Filename", "Clip"])
    }
    pub fn camera(&self) -> Option<&str> {
        self.get(&["Camera Model", "Camera Type", "Camera", "Sensor"])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "Clip Name: A001_C002\nFrame Width : 4096\nFrame Height: 2160\nFrame Rate: 23.976 fps\nStart Timecode: 01:02:03:04\nReel ID = A001\nCamera Model: V-RAPTOR\n\nFrame,Aperture,ISO,Kelvin\n0,2.8,800,5600\n1,2.8,800,5600\n";

    #[test]
    fn known_fields_are_read() {
        let m = ClipMeta::parse(SAMPLE);
        assert_eq!((m.width(), m.height()), (Some(4096), Some(2160)));
        assert_eq!(m.frame_rate(), Some(23.976));
        assert_eq!(m.timecode(), Some("01:02:03:04"));
        assert_eq!(m.reel(), Some("A001"));
        assert_eq!(m.clip_name(), Some("A001_C002"));
        assert_eq!(m.camera(), Some("V-RAPTOR"));
        let t = m.table.as_ref().unwrap();
        assert_eq!(t.header, ["Frame", "Aperture", "ISO", "Kelvin"]);
        assert_eq!(t.rows.len(), 2);
        assert_eq!(m.column("iso"), Some("800"));
    }

    #[test]
    fn everything_is_kept_and_odd_input_is_harmless() {
        let m = ClipMeta::parse(SAMPLE);
        assert_eq!(m.pairs.len(), 7);
        assert_eq!(ClipMeta::parse(""), ClipMeta::default());
        let junk = ClipMeta::parse(":::\n,,,\n=\n\u{0}\u{1f600}: x\n");
        assert!(junk.width().is_none() && junk.frame_rate().is_none());
        assert!(ClipMeta::parse("Frame Rate: 0").frame_rate().is_none());
        assert!(ClipMeta::parse("Width: abc").width().is_none());
    }
}
