//! Minimal PDF 1.4 writer owned by CAM-MARK (BL-3). Helvetica, multi-page, xref, trailer.

use crate::CameraAppsError;

const PAGE_W: i32 = 612;
const PAGE_H: i32 = 792;
const MARGIN: i32 = 48;
const LINE_H: i32 = 14;
const MAX_PAGES: usize = 64;
const MAX_LINES: usize = 4000;

/// Write a multi-page PDF 1.4 document from plain-text lines (ASCII-safe).
pub fn write_pdf(title: &str, lines: &[String]) -> Result<Vec<u8>, CameraAppsError> {
    if lines.len() > MAX_LINES {
        return Err(CameraAppsError::Invalid("PDF line count exceeds the limit".into()));
    }
    let usable = ((PAGE_H - 2 * MARGIN) / LINE_H).max(1) as usize;
    let mut pages: Vec<Vec<String>> = Vec::new();
    let mut current = vec![sanitize(title), String::new()];
    for line in lines {
        if current.len() >= usable {
            pages.push(current);
            current = Vec::new();
            if pages.len() >= MAX_PAGES {
                return Err(CameraAppsError::Invalid("PDF page count exceeds the limit".into()));
            }
        }
        current.push(sanitize(line));
    }
    if !current.is_empty() || pages.is_empty() {
        pages.push(current);
    }

    let mut objects: Vec<Vec<u8>> = Vec::new();
    // 1 catalog, 2 pages, 3 font, then pairs of page + content.
    objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    objects.push(Vec::new()); // pages filled later
    objects.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec());

    let mut kids = Vec::new();
    for page_lines in &pages {
        let content_id = objects.len() + 2; // 1-based after pushing page then content
        let page_id = objects.len() + 1;
        kids.push(format!("{page_id} 0 R"));
        let page =
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_W} {PAGE_H}] /Contents {content_id} 0 R /Resources << /Font << /F1 3 0 R >> >> >>");
        objects.push(page.into_bytes());
        let stream = page_stream(page_lines);
        let mut content = format!("<< /Length {} >>\nstream\n", stream.len()).into_bytes();
        content.extend_from_slice(stream.as_bytes());
        content.extend_from_slice(b"\nendstream");
        objects.push(content);
    }
    let pages_obj = format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), pages.len());
    if let Some(slot) = objects.get_mut(1) {
        *slot = pages_obj.into_bytes();
    }

    let mut out = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = vec![0u32];
    for (i, body) in objects.iter().enumerate() {
        let off = u32::try_from(out.len()).map_err(|_| CameraAppsError::Invalid("PDF is too large".into()))?;
        offsets.push(off);
        out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref_at = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    out.extend_from_slice(b"0000000000 65535 f \n");
    for off in offsets.iter().skip(1) {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n", objects.len() + 1).as_bytes());
    Ok(out)
}

/// Parse helpers used by tests: header, page count, extracted literal strings, xref/EOF.
pub fn inspect_pdf(bytes: &[u8]) -> Result<PdfInspect, CameraAppsError> {
    if !bytes.starts_with(b"%PDF-1.4") {
        return Err(CameraAppsError::Invalid("PDF header is not %PDF-1.4".into()));
    }
    if !bytes.windows(5).any(|w| w == b"%%EOF") {
        return Err(CameraAppsError::Invalid("PDF is missing %%EOF".into()));
    }
    if !bytes.windows(4).any(|w| w == b"xref") {
        return Err(CameraAppsError::Invalid("PDF is missing the xref table".into()));
    }
    if !bytes.windows(7).any(|w| w == b"trailer") {
        return Err(CameraAppsError::Invalid("PDF is missing the trailer".into()));
    }
    let text = String::from_utf8_lossy(bytes);
    let page_count = text.matches("/Type /Page ").count().saturating_sub(0);
    // `/Type /Pages` also contains `/Type /Page`; count `/Type /Page /Parent`.
    let pages = text.matches("/Type /Page /Parent").count();
    let mut strings = Vec::new();
    let raw = bytes;
    let mut i = 0usize;
    while i < raw.len() {
        if raw[i] == b'(' {
            let mut j = i + 1;
            let mut s = String::new();
            while j < raw.len() {
                match raw[j] {
                    b'\\' if j + 1 < raw.len() => {
                        s.push(raw[j + 1] as char);
                        j += 2;
                    }
                    b')' => break,
                    c => {
                        s.push(c as char);
                        j += 1;
                    }
                }
            }
            if !s.is_empty() {
                strings.push(s);
            }
            i = j.saturating_add(1);
        } else {
            i += 1;
        }
    }
    Ok(PdfInspect { pages: if pages > 0 { pages } else { page_count }, strings, has_helvetica: text.contains("/BaseFont /Helvetica") })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PdfInspect {
    pub pages: usize,
    pub strings: Vec<String>,
    pub has_helvetica: bool,
}

fn page_stream(lines: &[String]) -> String {
    let mut s = String::from("BT\n/F1 11 Tf\n");
    let mut y = PAGE_H - MARGIN;
    for line in lines {
        s.push_str(&format!("1 0 0 1 {MARGIN} {y} Tm\n({}) Tj\n", pdf_escape(line)));
        y -= LINE_H;
    }
    s.push_str("ET\n");
    s
}

fn pdf_escape(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            '\\' => out.push_str("\\\\"),
            '\n' | '\r' => out.push(' '),
            c if c.is_ascii() && !c.is_ascii_control() => out.push(c),
            _ => out.push('?'),
        }
    }
    out
}

fn sanitize(text: &str) -> String {
    text.chars().map(|c| if c.is_ascii() && !c.is_ascii_control() { c } else { '?' }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_header_pages_text_xref_and_eof() {
        let pdf = write_pdf("CAM-MARK", &["Shot list".into(), "Camera A 50 mm".into()]).unwrap();
        let info = inspect_pdf(&pdf).unwrap();
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(info.pages >= 1);
        assert!(info.has_helvetica);
        assert!(info.strings.iter().any(|s| s.contains("Shot list")));
        assert!(info.strings.iter().any(|s| s.contains("Camera A")));
        assert!(pdf.windows(5).any(|w| w == b"%%EOF"));
    }
}
