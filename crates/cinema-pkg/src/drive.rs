//! Read-only check of a DCP delivery drive (CINECERT WP13).
//!
//! ISDCF's drive recommendation, as the plan summarises it: an MBR partition table, one Linux
//! partition, ext2 or ext3 with 128-byte inodes (older cinema servers cannot mount ext4 or larger
//! inodes). [`inspect`] reads the partition table and the ext superblock from a disk image or a
//! block device opened read-only, and says what does not match. It never writes: formatting a
//! drive is left to the operator, with the command the report suggests.

use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};

use crate::{Error, Result};

const SECTOR: u64 = 512;
/// The largest drive an MBR partition covers: 2^32 sectors of 512 bytes (ISDCF Doc 3, 4.2).
const MBR_LIMIT: u64 = (1 << 32) * SECTOR;
const EXT_MAGIC: u16 = 0xEF53;
/// ext4-only incompatible features: extents, 64-bit, flex_bg.
const EXT4_INCOMPAT: u32 = 0x40 | 0x80 | 0x200;
const HAS_JOURNAL: u32 = 0x4;

/// Partition table found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Table {
    /// A classic MBR.
    Mbr,
    /// A GUID partition table behind a protective MBR.
    Gpt,
    /// No partition table: a file system on the whole device, or nothing recognisable.
    None,
}

/// One MBR partition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Partition {
    /// Partition type byte (0x83 Linux).
    pub kind: u8,
    /// First sector.
    pub start: u64,
    /// Length in sectors.
    pub sectors: u64,
}

/// File system of the first partition (or of the whole device without a table).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileSystem {
    /// ext2: no journal.
    Ext2,
    /// ext3: journal, no ext4-only features.
    Ext3,
    /// ext4 features present.
    Ext4,
    /// No ext superblock.
    Other,
}

/// What [`inspect`] found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DriveReport {
    /// Partition table.
    pub table: Table,
    /// Used MBR partitions.
    pub partitions: Vec<Partition>,
    /// File system checked.
    pub file_system: FileSystem,
    /// Inode size in bytes, for an ext file system.
    pub inode_size: Option<u16>,
    /// Block size in bytes, for an ext file system.
    pub block_size: Option<u32>,
    /// Deviations from the recommendation, `DRIVE.<WHAT>: …`. Empty means the drive matches.
    pub findings: Vec<String>,
}

fn read_at<R: Read + Seek>(r: &mut R, at: u64, buf: &mut [u8]) -> Result<bool> {
    r.seek(SeekFrom::Start(at))?;
    let mut n = 0;
    while n < buf.len() {
        match r.read(&mut buf[n..]) {
            Ok(0) => return Ok(false),
            Ok(k) => n += k,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(true)
}

fn u16le(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32le(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// Inspect a drive or disk image.
pub fn inspect<R: Read + Seek>(mut r: R) -> Result<DriveReport> {
    let mut mbr = [0u8; 512];
    if !read_at(&mut r, 0, &mut mbr)? {
        return Err(Error::Delivery("drive: shorter than one sector".into()));
    }
    let mut partitions = Vec::new();
    let table = if mbr[510] == 0x55 && mbr[511] == 0xAA {
        for i in 0..4 {
            let e = &mbr[446 + 16 * i..446 + 16 * (i + 1)];
            let p = Partition { kind: e[4], start: u64::from(u32le(e, 8)), sectors: u64::from(u32le(e, 12)) };
            if p.kind != 0 && p.sectors != 0 {
                partitions.push(p);
            }
        }
        if partitions.iter().any(|p| p.kind == 0xEE) { Table::Gpt } else { Table::Mbr }
    } else {
        Table::None
    };
    let fs_start = match table {
        Table::Mbr => partitions.first().map(|p| p.start.saturating_mul(SECTOR)),
        Table::None => Some(0),
        Table::Gpt => None,
    };
    let mut findings = Vec::new();
    if table == Table::Mbr {
        let size = r.seek(SeekFrom::End(0))?;
        if size > MBR_LIMIT {
            findings.push(format!("DRIVE.SIZE: {size} bytes; an MBR covers at most 2 TB, so a larger drive should not be used"));
        }
    }
    let (mut file_system, mut inode_size, mut block_size) = (FileSystem::Other, None, None);
    if let Some(start) = fs_start {
        let mut sb = [0u8; 1024];
        if read_at(&mut r, start.saturating_add(1024), &mut sb)? && u16le(&sb, 56) == EXT_MAGIC {
            let rev = u32le(&sb, 76);
            let compat = u32le(&sb, 92);
            let incompat = u32le(&sb, 96);
            inode_size = Some(if rev == 0 { 128 } else { u16le(&sb, 88) });
            block_size = 1024u32.checked_shl(u32le(&sb, 24));
            file_system = if incompat & EXT4_INCOMPAT != 0 {
                FileSystem::Ext4
            } else if compat & HAS_JOURNAL != 0 {
                FileSystem::Ext3
            } else {
                FileSystem::Ext2
            };
        }
    }
    match table {
        Table::Mbr => {}
        Table::Gpt => findings.push("DRIVE.TABLE: GUID partition table; the recommendation is an MBR".to_string()),
        Table::None => findings.push("DRIVE.TABLE: no MBR partition table".to_string()),
    }
    if table == Table::Mbr {
        if partitions.len() != 1 {
            findings.push(format!("DRIVE.PARTITION: {} partitions; the recommendation is one", partitions.len()));
        }
        if let Some(p) = partitions.first().filter(|p| p.kind != 0x83) {
            findings.push(format!("DRIVE.PARTITION: first partition type {:#04x}; Linux is 0x83", p.kind));
        }
    }
    match file_system {
        FileSystem::Ext2 | FileSystem::Ext3 => {}
        FileSystem::Ext4 => findings.push("DRIVE.FS: ext4 features (extents, 64bit or flex_bg); use ext2 or ext3".to_string()),
        FileSystem::Other => findings.push("DRIVE.FS: no ext2 / ext3 file system".to_string()),
    }
    if let Some(n) = inode_size.filter(|&n| n != 128) {
        findings.push(format!("DRIVE.INODE: inode size {n}; the recommendation is 128"));
    }
    Ok(DriveReport { table, partitions, file_system, inode_size, block_size, findings })
}

/// The command that formats a partition as the recommendation asks. Shown, never run.
pub fn format_hint(partition: &str) -> String {
    format!("mkfs -t ext3 -I 128 -m 0 {partition}")
}

/// The commands that partition a device as the recommendation asks (ISDCF Doc 3, 4.3): a new
/// MBR with one primary partition over the whole device. Shown, never run.
pub fn partition_hint(device: &str) -> [String; 2] {
    [format!("parted -s {device} mklabel msdos"), format!("parted -s -a optimal {device} mkpart primary 0% 100%")]
}

/// Which kind of asset map a directory holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapKind {
    /// `ASSETMAP.xml`: SMPTE ST 429-9.
    Smpte,
    /// `ASSETMAP`: Interop.
    Interop,
}

/// One asset map found on the media.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundMap {
    /// The directory holding it, relative to the root; empty for the root itself.
    pub dir: PathBuf,
    /// SMPTE or Interop.
    pub kind: MapKind,
}

/// What a delivery drive's contents hold, found by the ISDCF Doc 3 section 7.3 algorithm.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContentScan {
    /// The asset maps, in the order found: the root's alone, or one per top-level directory in
    /// name order.
    pub maps: Vec<FoundMap>,
    /// Deviations, `DRIVE.<WHAT>: …`. Empty means the contents match the recommendation.
    pub findings: Vec<String>,
}

/// Directories at the top level that are never searched.
const SKIPPED: [&str; 2] = ["lost+found", "RECYCLER"];
/// The deepest directory the permission walk enters.
const MAX_DEPTH: usize = 64;
/// How many permission findings are listed before the rest is only counted.
const MAX_PERMISSION_FINDINGS: usize = 20;

fn map_in(dir: &Path) -> Option<MapKind> {
    let is_file = |n: &str| fs::symlink_metadata(dir.join(n)).is_ok_and(|m| m.is_file());
    if is_file("ASSETMAP.xml") {
        Some(MapKind::Smpte)
    } else if is_file("ASSETMAP") {
        Some(MapKind::Interop)
    } else {
        None
    }
}

/// The asset paths an asset map names that leave its directory: absolute, or climbing out with
/// `..`. Asset paths are relative to the asset map's directory, and the files of one top-level
/// directory must not refer to another (ISDCF Doc 3, 7.3).
fn leaving_paths(map: &Path) -> Vec<String> {
    let Ok(text) = fs::read_to_string(map) else { return Vec::new() };
    let Ok(doc) = roxmltree::Document::parse_with_options(&text, roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() }) else {
        return Vec::new();
    };
    doc.descendants()
        .filter(|n| n.is_element() && n.tag_name().name() == "Path")
        .filter_map(|n| n.text())
        .map(str::trim)
        .filter(|p| p.starts_with('/') || Path::new(p).components().any(|c| matches!(c, Component::ParentDir)))
        .map(str::to_string)
        .collect()
}

fn check_permissions(dir: &Path, depth: usize, findings: &mut Vec<String>, count: &mut usize) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let path = e.path();
        let Ok(meta) = fs::symlink_metadata(&path) else { continue };
        let mode = meta.permissions().mode();
        let (ok, what) = if meta.is_dir() {
            (mode & 0o005 == 0o005, "directory is not readable and searchable by other users")
        } else if meta.is_file() {
            (mode & 0o004 != 0, "file is not readable by other users")
        } else {
            continue;
        };
        if !ok {
            *count += 1;
            if *count <= MAX_PERMISSION_FINDINGS {
                findings.push(format!("DRIVE.PERMISSION: {}: {what}", path.display()));
            }
        }
        if meta.is_dir() && depth < MAX_DEPTH {
            check_permissions(&path, depth + 1, findings, count);
        }
    }
}

/// Find the content of a mounted delivery drive and check it against ISDCF Doc 3, sections 5
/// and 7.3. Read-only.
///
/// An `ASSETMAP.xml` in the root, else an `ASSETMAP` in the root, is the one asset map and ends
/// the search. Otherwise each top-level directory is looked at in name order, except
/// `lost+found` and `RECYCLER`: its `ASSETMAP.xml`, else its `ASSETMAP`, is a map; a directory
/// with neither is ignored. Nested directories are never searched. Findings: no map at all, a
/// root map that hides maps in top-level directories, a map that refers outside its own
/// directory, and files or directories that other users cannot read.
pub fn scan_content(root: &Path) -> Result<ContentScan> {
    let mut scan = ContentScan::default();
    if let Some(kind) = map_in(root) {
        scan.maps.push(FoundMap { dir: PathBuf::new(), kind });
    }
    let mut dirs: Vec<(String, PathBuf)> = fs::read_dir(root)?
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| Some((e.file_name().into_string().ok()?, e.path())))
        .filter(|(name, _)| !SKIPPED.contains(&name.as_str()))
        .collect();
    dirs.sort();
    if scan.maps.is_empty() {
        for (name, path) in &dirs {
            if let Some(kind) = map_in(path) {
                scan.maps.push(FoundMap { dir: PathBuf::from(name), kind });
            }
        }
    } else {
        let hidden: Vec<&str> = dirs.iter().filter(|(_, p)| map_in(p).is_some()).map(|(n, _)| n.as_str()).collect();
        if !hidden.is_empty() {
            scan.findings.push(format!("DRIVE.ROOTMAP: the asset map in the root ends the search, so the asset maps in {} are not found", hidden.join(", ")));
        }
    }
    if scan.maps.is_empty() {
        scan.findings.push("DRIVE.NOMAP: no ASSETMAP.xml or ASSETMAP in the root or in a top-level directory".to_string());
    }
    for m in &scan.maps {
        let dir = root.join(&m.dir);
        let file = dir.join(if m.kind == MapKind::Smpte { "ASSETMAP.xml" } else { "ASSETMAP" });
        for p in leaving_paths(&file) {
            scan.findings.push(format!("DRIVE.REFERENCE: the asset map in {:?} names {p}, outside its own directory", m.dir.display().to_string()));
        }
    }
    let mut count = 0;
    let mut perms = Vec::new();
    for (name, path) in std::iter::once((String::new(), root.to_path_buf())).chain(dirs) {
        if name.is_empty() {
            // the root's own files; the top-level directories follow one by one
            if let Ok(entries) = fs::read_dir(root) {
                let mut files: Vec<_> = entries.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_file())).collect();
                files.sort_by_key(|e| e.file_name());
                for e in files {
                    if e.metadata().is_ok_and(|m| m.permissions().mode() & 0o004 == 0) {
                        count += 1;
                        if count <= MAX_PERMISSION_FINDINGS {
                            perms.push(format!("DRIVE.PERMISSION: {}: file is not readable by other users", e.path().display()));
                        }
                    }
                }
            }
            continue;
        }
        if fs::symlink_metadata(&path).is_ok_and(|m| m.permissions().mode() & 0o005 != 0o005) {
            count += 1;
            if count <= MAX_PERMISSION_FINDINGS {
                perms.push(format!("DRIVE.PERMISSION: {}: directory is not readable and searchable by other users", path.display()));
            }
        }
        check_permissions(&path, 1, &mut perms, &mut count);
    }
    if count > MAX_PERMISSION_FINDINGS {
        perms.push(format!("DRIVE.PERMISSION: {} more files and directories are not readable by other users", count - MAX_PERMISSION_FINDINGS));
    }
    scan.findings.extend(perms);
    Ok(scan)
}
