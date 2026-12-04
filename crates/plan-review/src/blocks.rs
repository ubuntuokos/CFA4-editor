//! Markdown block model: a flat list of sections, each with its blocks.

use std::collections::HashSet;
use std::ops::Range;

use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use serde::{Deserialize, Serialize};

use crate::limits::MAX_BLOCKS;

/// What a block is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BlockKind {
    /// A paragraph.
    Paragraph,
    /// A fenced or indented code block; `lang` is the info string if any.
    Code {
        /// The language tag.
        lang: Option<String>,
    },
    /// A table; cells are tab-separated, rows newline-separated in the canonical text.
    Table,
    /// One list item (nested items are separate blocks); `checked` is set for a task item.
    ListItem {
        /// Nesting depth, 0 for the outer list.
        depth: u32,
        /// `Some` for a `[ ]` / `[x]` item.
        checked: Option<bool>,
    },
    /// A block quote that is not an alert.
    Quote,
    /// A GitHub-style alert (`> [!WARNING]`); `label` is the lower-case alert kind.
    Alert {
        /// `note`, `tip`, `important`, `warning` or `caution`.
        label: String,
    },
    /// Raw HTML. It is kept as source text and **never rendered**.
    HtmlSource,
    /// A thematic break.
    Rule,
    /// A YAML-style metadata block at the start of the document.
    Metadata,
}

/// One block with its canonical text and source range.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    /// The block kind.
    pub kind: BlockKind,
    /// Canonical plain text.
    pub text: String,
    /// Byte range in the newline-normalised source.
    pub src_start: usize,
    /// End of the byte range (exclusive).
    pub src_end: usize,
}

/// A section: a heading and the blocks up to the next heading.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Section {
    /// Stable key within the plan version: slug of the title, `-2`, `-3`… for repeats; empty for the preamble.
    pub key: String,
    /// Heading level 1..=6; 0 for the preamble (blocks before the first heading).
    pub level: u8,
    /// Heading text (canonical).
    pub title: String,
    /// The blocks of the section.
    pub blocks: Vec<Block>,
}

/// The whole plan as sections.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct BlockModel {
    /// Sections in document order.
    pub sections: Vec<Section>,
    /// `true` if the block limit stopped the parse.
    pub truncated: bool,
}

impl BlockModel {
    /// Total number of blocks.
    pub fn block_count(&self) -> usize {
        self.sections.iter().map(|s| s.blocks.len()).sum()
    }
}

fn level_num(l: HeadingLevel) -> u8 {
    match l {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

fn slug(title: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in title.chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() { "section".to_owned() } else { out }
}

/// An open block while its events stream by.
struct Open {
    kind: BlockKind,
    text: String,
    range: Range<usize>,
}

/// Parse newline-normalised Markdown into the block model. Never panics; stops at [`MAX_BLOCKS`].
pub fn parse_blocks(src: &str) -> BlockModel {
    let mut opts = Options::empty();
    opts.insert(Options::ENABLE_TABLES);
    opts.insert(Options::ENABLE_TASKLISTS);
    opts.insert(Options::ENABLE_STRIKETHROUGH);
    opts.insert(Options::ENABLE_GFM);
    opts.insert(Options::ENABLE_YAML_STYLE_METADATA_BLOCKS);

    let mut model = BlockModel::default();
    let mut used_keys: HashSet<String> = HashSet::new();
    let mut current = Section { key: String::new(), level: 0, title: String::new(), blocks: Vec::new() };
    let mut heading: Option<(u8, String)> = None;
    // Stack: containers that collect text (item, quote, table, paragraph, code, metadata).
    let mut stack: Vec<Open> = Vec::new();
    let mut list_depth: u32 = 0;
    let mut count = 0usize;

    let finish = |sec: &mut Section, b: Open, model: &mut BlockModel, count: &mut usize| {
        if *count >= MAX_BLOCKS {
            model.truncated = true;
            return;
        }
        *count += 1;
        sec.blocks.push(Block { kind: b.kind, text: b.text.trim_end_matches('\n').to_owned(), src_start: b.range.start, src_end: b.range.end });
    };

    for (ev, range) in Parser::new_ext(src, opts).into_offset_iter() {
        if model.truncated {
            break;
        }
        match ev {
            Event::Start(Tag::Heading { level, .. }) => {
                heading = Some((level_num(level), String::new()));
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some((lvl, title)) = heading.take() {
                    let done = std::mem::replace(&mut current, Section { key: String::new(), level: lvl, title: title.trim().to_owned(), blocks: Vec::new() });
                    if done.level > 0 || !done.blocks.is_empty() {
                        model.sections.push(done);
                    }
                    let base = slug(&current.title);
                    let mut key = base.clone();
                    let mut n = 2;
                    while !used_keys.insert(key.clone()) {
                        key = format!("{base}-{n}");
                        n += 1;
                    }
                    current.key = key;
                }
            }
            Event::Start(Tag::Paragraph) => stack.push(Open { kind: BlockKind::Paragraph, text: String::new(), range }),
            Event::End(TagEnd::Paragraph) => {
                if let Some(b) = stack.pop() {
                    // A paragraph inside an item or quote only adds text to its container.
                    if let Some(parent) = stack.last_mut() {
                        if !parent.text.is_empty() && !parent.text.ends_with('\n') {
                            parent.text.push('\n');
                        }
                        parent.text.push_str(&b.text);
                    } else {
                        finish(&mut current, b, &mut model, &mut count);
                    }
                }
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                let lang = match kind {
                    pulldown_cmark::CodeBlockKind::Fenced(info) => {
                        let l = info.split_whitespace().next().unwrap_or("");
                        (!l.is_empty()).then(|| l.to_owned())
                    }
                    pulldown_cmark::CodeBlockKind::Indented => None,
                };
                stack.push(Open { kind: BlockKind::Code { lang }, text: String::new(), range });
            }
            Event::End(TagEnd::CodeBlock) => {
                if let Some(b) = stack.pop() {
                    finish(&mut current, b, &mut model, &mut count);
                }
            }
            Event::Start(Tag::Table(_)) => stack.push(Open { kind: BlockKind::Table, text: String::new(), range }),
            Event::End(TagEnd::Table) => {
                if let Some(b) = stack.pop() {
                    finish(&mut current, b, &mut model, &mut count);
                }
            }
            Event::End(TagEnd::TableRow) | Event::End(TagEnd::TableHead) => {
                if let Some(t) = stack.last_mut()
                    && t.kind == BlockKind::Table
                {
                    if t.text.ends_with('\t') {
                        t.text.pop();
                    }
                    t.text.push('\n');
                }
            }
            Event::End(TagEnd::TableCell) => {
                if let Some(t) = stack.last_mut()
                    && t.kind == BlockKind::Table
                {
                    t.text.push('\t');
                }
            }
            Event::Start(Tag::List(_)) => list_depth = list_depth.saturating_add(1),
            Event::End(TagEnd::List(_)) => list_depth = list_depth.saturating_sub(1),
            Event::Start(Tag::Item) => {
                stack.push(Open { kind: BlockKind::ListItem { depth: list_depth.saturating_sub(1), checked: None }, text: String::new(), range });
            }
            Event::TaskListMarker(done) => {
                if let Some(Open { kind: BlockKind::ListItem { checked, .. }, .. }) = stack.last_mut() {
                    *checked = Some(done);
                }
            }
            Event::End(TagEnd::Item) => {
                if let Some(b) = stack.pop() {
                    finish(&mut current, b, &mut model, &mut count);
                }
            }
            Event::Start(Tag::BlockQuote(k)) => {
                let kind = match k {
                    Some(k) => BlockKind::Alert { label: format!("{k:?}").to_lowercase() },
                    None => BlockKind::Quote,
                };
                stack.push(Open { kind, text: String::new(), range });
            }
            Event::End(TagEnd::BlockQuote(_)) => {
                if let Some(b) = stack.pop() {
                    finish(&mut current, b, &mut model, &mut count);
                }
            }
            Event::Start(Tag::MetadataBlock(_)) => stack.push(Open { kind: BlockKind::Metadata, text: String::new(), range }),
            Event::End(TagEnd::MetadataBlock(_)) => {
                if let Some(b) = stack.pop() {
                    finish(&mut current, b, &mut model, &mut count);
                }
            }
            Event::Html(h) if stack.is_empty() => {
                finish(&mut current, Open { kind: BlockKind::HtmlSource, text: h.to_string(), range }, &mut model, &mut count);
            }
            Event::Rule => {
                finish(&mut current, Open { kind: BlockKind::Rule, text: String::new(), range }, &mut model, &mut count);
            }
            Event::Text(t) | Event::Code(t) | Event::InlineHtml(t) | Event::Html(t) => push_text(&mut heading, &mut stack, &t),
            Event::SoftBreak => push_text(&mut heading, &mut stack, " "),
            Event::HardBreak => push_text(&mut heading, &mut stack, "\n"),
            _ => {}
        }
    }
    if current.level > 0 || !current.blocks.is_empty() {
        model.sections.push(current);
    }
    model
}

fn push_text(heading: &mut Option<(u8, String)>, stack: &mut [Open], t: &str) {
    if let Some((_, h)) = heading {
        h.push_str(t);
    } else if let Some(top) = stack.last_mut() {
        top.text.push_str(t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sections_and_keys() {
        let m = parse_blocks("intro\n\n# A\n\ntext\n\n## B\n\n# A\n\nagain\n");
        let keys: Vec<_> = m.sections.iter().map(|s| (s.key.as_str(), s.level)).collect();
        assert_eq!(keys, vec![("", 0), ("a", 1), ("b", 2), ("a-2", 1)]);
        assert_eq!(m.sections[1].blocks[0].text, "text");
    }

    #[test]
    fn kinds() {
        let src = "# T\n\n- [ ] one\n- [x] two\n  - nested\n\n```rust\nfn x() {}\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n> [!WARNING]\n> careful\n\n<script>alert(1)</script>\n\n---\n";
        let m = parse_blocks(src);
        let kinds: Vec<_> = m.sections[0].blocks.iter().map(|b| b.kind.clone()).collect();
        assert!(kinds.contains(&BlockKind::ListItem { depth: 0, checked: Some(false) }));
        assert!(kinds.contains(&BlockKind::ListItem { depth: 0, checked: Some(true) }));
        assert!(kinds.contains(&BlockKind::ListItem { depth: 1, checked: None }));
        assert!(kinds.contains(&BlockKind::Code { lang: Some("rust".into()) }));
        assert!(kinds.contains(&BlockKind::Table));
        assert!(kinds.contains(&BlockKind::Alert { label: "warning".into() }));
        assert!(kinds.contains(&BlockKind::HtmlSource));
        assert!(kinds.contains(&BlockKind::Rule));
        let table = m.sections[0].blocks.iter().find(|b| b.kind == BlockKind::Table).map(|b| b.text.clone());
        assert_eq!(table.as_deref(), Some("a\tb\n1\t2"));
    }

    #[test]
    fn html_is_source_not_text() {
        let m = parse_blocks("<img src=x onerror=alert(1)>\n");
        assert_eq!(m.sections[0].blocks[0].kind, BlockKind::HtmlSource);
    }

    #[test]
    fn hostile_input_does_not_panic() {
        for s in ["", "#", "```", "| a |\n|", &"> ".repeat(5000), &"- ".repeat(5000), "\u{0}\u{feff}# x"] {
            let _ = parse_blocks(s);
        }
    }
}
