//! Premiere Pro project (`.prproj`) reader, P1 of `PRPROJ-IMPORT` (plan in `CFA4-Plans`).
//!
//! A `.prproj` is a gzip-compressed XML document whose root element is `PremiereData`. The objects
//! in it are tied together by identifiers: an element with an `ObjectID` (a number) or an
//! `ObjectUID` (a UUID) is an object, and an element with an `ObjectRef` or an `ObjectURef`
//! points at one. This module reads exactly that layer and nothing about what the objects mean:
//!
//! - [`sniff`] recognises a project from its first bytes;
//! - [`unpack`] inflates it with a hard ceiling on the output (a compression bomb is an error, not a
//!   memory allocation);
//! - [`Graph`] indexes the objects and follows references with a visited set and a bounded depth
//!   (a reference cycle ends the walk, it never loops).
//!
//! [`read`] turns the objects into a [`read::Document`] (sequences, tracks, clips, bins, markers and
//! clip controls). Mapping it onto a CFA4 project is the next step (B); until then [`import`] checks
//! the document and answers that nothing can be imported yet, so the file is never silently treated
//! as empty.
//!
//! Sources: this file was written from the plan; [`read`] is ported from a documented MIT reader
//! (plan decision D19). No Adobe application content is read (R4.6).
//!
//! Never-crash (R2): every number in the document is hostile. The unpacked size, the node count, the
//! object count and the reference depth are bounded by the constants below.

use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Read;

use roxmltree::{Document, Node, NodeId};

use crate::{Error, Format, ImportOptions, Imported, Result};

pub mod read;

/// Most bytes a project may inflate to (the XML of a large production is some tens of MiB).
pub const MAX_UNPACKED_BYTES: usize = 256 * 1024 * 1024;
/// Most XML nodes (elements, text, comments) one document may hold.
pub const MAX_NODES: u32 = 8_000_000;
/// Most objects (elements with an `ObjectID` or `ObjectUID`) the index holds.
pub const MAX_OBJECTS: usize = 4_000_000;
/// Most reference hops [`Graph::reachable`] follows from its start.
pub const MAX_REF_DEPTH: usize = 64;

const ROOT: &str = "PremiereData";
/// How much of an inflated project [`sniff`] looks at.
const SNIFF_BYTES: usize = 1024;

/// Whether `bytes` is a Premiere project: gzip whose XML starts with `<PremiereData`, or that XML
/// uncompressed. Looks at the first kilobyte only; never inflates more.
pub(crate) fn sniff(bytes: &[u8]) -> bool {
    let head = match head_text(bytes) {
        Some(h) => h,
        None => return false,
    };
    has_root(&head)
}

fn head_text(bytes: &[u8]) -> Option<String> {
    let mut buf = Vec::with_capacity(SNIFF_BYTES);
    if is_gzip(bytes) {
        // a truncated or damaged stream is simply "not recognised"
        flate2::read::GzDecoder::new(bytes).take(SNIFF_BYTES as u64).read_to_end(&mut buf).ok()?;
        if buf.is_empty() {
            return None;
        }
    } else {
        buf.extend_from_slice(&bytes[..bytes.len().min(SNIFF_BYTES)]);
    }
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn is_gzip(bytes: &[u8]) -> bool {
    bytes.len() >= 3 && bytes[0] == 0x1f && bytes[1] == 0x8b && bytes[2] == 0x08
}

/// The head of an XML document names `PremiereData` as its root element.
fn has_root(head: &str) -> bool {
    let head = head.trim_start_matches('\u{feff}');
    head.trim_start().starts_with('<') && head.contains(&format!("<{ROOT}"))
}

/// The XML text of a project: inflates gzip (to at most [`MAX_UNPACKED_BYTES`]) or takes plain XML.
pub fn unpack(bytes: &[u8]) -> Result<String> {
    unpack_limited(bytes, MAX_UNPACKED_BYTES)
}

/// [`unpack`] with an explicit ceiling on the output.
pub fn unpack_limited(bytes: &[u8], max_bytes: usize) -> Result<String> {
    let raw = if is_gzip(bytes) {
        let mut out = Vec::new();
        let limit = (max_bytes as u64).saturating_add(1);
        flate2::read::GzDecoder::new(bytes)
            .take(limit)
            .read_to_end(&mut out)
            .map_err(|e| Error::parse(Format::Prproj, format!("the gzip stream is damaged: {e}")))?;
        out
    } else {
        bytes.to_vec()
    };
    if raw.len() > max_bytes {
        return Err(Error::parse(Format::Prproj, format!("the project is larger than {} MiB unpacked", max_bytes / (1024 * 1024))));
    }
    let raw = raw.strip_prefix(&[0xef, 0xbb, 0xbf][..]).unwrap_or(&raw).to_vec();
    String::from_utf8(raw).map_err(|_| Error::parse(Format::Prproj, "the project is not UTF-8 text"))
}

/// Parse unpacked project XML and check that it is a Premiere project.
pub fn parse(text: &str) -> Result<Document<'_>> {
    let doc = crate::xml::parse_limited(text, MAX_NODES).map_err(|m| Error::parse(Format::Prproj, m))?;
    if doc.root_element().tag_name().name() != ROOT {
        return Err(Error::parse(Format::Prproj, format!("the root element is not {ROOT}")));
    }
    Ok(doc)
}

/// The objects of a project and what points at what.
pub struct Graph<'a, 'i> {
    by_id: HashMap<&'a str, Node<'a, 'i>>,
    by_uid: HashMap<&'a str, Node<'a, 'i>>,
    objects: usize,
    duplicate_ids: usize,
    dangling_refs: usize,
}

/// The objects one walk through the references reached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reach {
    /// Object elements, in the order they were first reached (the start first).
    pub nodes: Vec<NodeId>,
    /// The walk stopped at [`MAX_REF_DEPTH`] before it ran out of references.
    pub truncated: bool,
}

impl<'a, 'i> Graph<'a, 'i> {
    /// Index every object of `doc`. More than [`MAX_OBJECTS`] objects is an error.
    pub fn build(doc: &'a Document<'i>) -> Result<Self> {
        let mut g = Graph { by_id: HashMap::new(), by_uid: HashMap::new(), objects: 0, duplicate_ids: 0, dangling_refs: 0 };
        for node in doc.descendants().filter(Node::is_element) {
            let id = node.attribute("ObjectID");
            let uid = node.attribute("ObjectUID");
            if id.is_none() && uid.is_none() {
                continue;
            }
            g.objects += 1;
            if g.objects > MAX_OBJECTS {
                return Err(Error::parse(Format::Prproj, format!("the project has more than {MAX_OBJECTS} objects")));
            }
            if let Some(id) = id {
                // the first object keeps the identifier
                if g.by_id.contains_key(id) {
                    g.duplicate_ids += 1;
                } else {
                    g.by_id.insert(id, node);
                }
            }
            if let Some(uid) = uid {
                g.by_uid.entry(uid).or_insert(node);
            }
        }
        for node in doc.descendants().filter(Node::is_element) {
            if is_reference(node) && g.resolve(node).is_none() {
                g.dangling_refs += 1;
            }
        }
        Ok(g)
    }

    /// How many objects the document holds.
    pub fn object_count(&self) -> usize {
        self.objects
    }

    /// How many objects reused an `ObjectID` that an earlier object already had.
    pub fn duplicate_ids(&self) -> usize {
        self.duplicate_ids
    }

    /// How many references point at an object that is not in the document.
    pub fn dangling_refs(&self) -> usize {
        self.dangling_refs
    }

    /// The object with this `ObjectID`.
    pub fn object(&self, id: &str) -> Option<Node<'a, 'i>> {
        self.by_id.get(id).copied()
    }

    /// The object with this `ObjectUID`.
    pub fn object_by_uid(&self, uid: &str) -> Option<Node<'a, 'i>> {
        self.by_uid.get(uid).copied()
    }

    /// The object a reference element points at (`ObjectRef` by id, else `ObjectURef` by UID).
    pub fn resolve(&self, node: Node<'a, 'i>) -> Option<Node<'a, 'i>> {
        if let Some(id) = node.attribute("ObjectRef") {
            return self.object(id);
        }
        node.attribute("ObjectURef").and_then(|uid| self.object_by_uid(uid))
    }

    /// Every object reachable from `start` through references, breadth first. Each object appears
    /// once, so a reference cycle ends the walk; the walk follows at most [`MAX_REF_DEPTH`] hops.
    pub fn reachable(&self, start: Node<'a, 'i>) -> Reach {
        let mut seen: HashSet<NodeId> = HashSet::new();
        let mut nodes = Vec::new();
        let mut queue: VecDeque<(Node<'a, 'i>, usize)> = VecDeque::new();
        let mut truncated = false;
        seen.insert(start.id());
        nodes.push(start.id());
        queue.push_back((start, 0));
        while let Some((node, depth)) = queue.pop_front() {
            for inner in node.descendants().filter(|n| n.is_element() && is_reference(*n)) {
                let Some(target) = self.resolve(inner) else { continue };
                if seen.contains(&target.id()) {
                    continue;
                }
                if depth + 1 > MAX_REF_DEPTH {
                    truncated = true;
                    continue;
                }
                seen.insert(target.id());
                nodes.push(target.id());
                queue.push_back((target, depth + 1));
            }
        }
        Reach { nodes, truncated }
    }
}

fn is_reference(node: Node<'_, '_>) -> bool {
    node.has_attribute("ObjectRef") || node.has_attribute("ObjectURef")
}

/// Import a project. It checks the document and indexes its objects; the mapping onto a CFA4 project
/// follows in step B, so a project with content answers that it cannot be imported yet, and an empty one is
/// [`Error::Empty`].
pub(crate) fn import(bytes: &[u8], _opts: &ImportOptions) -> Result<Imported> {
    let text = unpack(bytes)?;
    let doc = parse(&text)?;
    let graph = Graph::build(&doc)?;
    if graph.object_count() == 0 {
        return Err(Error::Empty);
    }
    Err(Error::Other("reading the sequences of a Premiere project is not available yet".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flood_of_elements_hits_the_node_limit() {
        let flood = format!("<PremiereData>{}</PremiereData>", "<a/>".repeat(1000));
        assert!(crate::xml::parse_limited(&flood, 100).is_err());
        assert!(crate::xml::parse_limited(&flood, 5000).is_ok());
        assert!(parse(&flood).is_ok());
    }
}
