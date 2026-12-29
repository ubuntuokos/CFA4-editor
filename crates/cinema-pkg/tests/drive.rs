//! DCP drive check on synthetic disk images, and on real ext2 / ext3 / ext4 images when
//! `mkfs.ext2` and friends are installed (skipped otherwise).

use std::io::Cursor;
use std::path::PathBuf;
use std::process::Command;

use cfa4_cinema_pkg::drive::{self, FileSystem, MapKind, Table};
use std::os::unix::fs::PermissionsExt;

/// A disk image: optional MBR with one partition of `kind` at sector 2048, and an ext superblock.
fn image(mbr: Option<u8>, journal: bool, incompat: u32, inode: u16) -> Vec<u8> {
    let start = if mbr.is_some() { 2048 * 512 } else { 0 };
    let mut d = vec![0u8; start + 4096];
    if let Some(kind) = mbr {
        d[446 + 4] = kind;
        d[446 + 8..446 + 12].copy_from_slice(&2048u32.to_le_bytes());
        d[446 + 12..446 + 16].copy_from_slice(&100_000u32.to_le_bytes());
        d[510] = 0x55;
        d[511] = 0xAA;
    }
    let sb = start + 1024;
    d[sb + 24..sb + 28].copy_from_slice(&2u32.to_le_bytes()); // 4096-byte blocks
    d[sb + 56..sb + 58].copy_from_slice(&0xEF53u16.to_le_bytes());
    d[sb + 76..sb + 80].copy_from_slice(&1u32.to_le_bytes());
    d[sb + 88..sb + 90].copy_from_slice(&inode.to_le_bytes());
    d[sb + 92..sb + 96].copy_from_slice(&(if journal { 4u32 } else { 0 }).to_le_bytes());
    d[sb + 96..sb + 100].copy_from_slice(&incompat.to_le_bytes());
    d
}

#[test]
fn recommended_drive_has_no_findings() {
    let r = drive::inspect(Cursor::new(image(Some(0x83), true, 0, 128))).unwrap();
    assert_eq!((r.table, r.file_system, r.inode_size, r.block_size), (Table::Mbr, FileSystem::Ext3, Some(128), Some(4096)));
    assert!(r.findings.is_empty(), "{:?}", r.findings);
    let r = drive::inspect(Cursor::new(image(Some(0x83), false, 0, 128))).unwrap();
    assert_eq!(r.file_system, FileSystem::Ext2);
    assert!(r.findings.is_empty());
}

#[test]
fn deviations_are_reported() {
    let has = |img: Vec<u8>, what: &str| drive::inspect(Cursor::new(img)).unwrap().findings.iter().any(|f| f.starts_with(what));
    assert!(has(image(Some(0x83), true, 0x40, 256), "DRIVE.FS"));
    assert!(has(image(Some(0x83), true, 0, 256), "DRIVE.INODE"));
    assert!(has(image(Some(0x07), true, 0, 128), "DRIVE.PARTITION"));
    assert!(has(image(Some(0xEE), true, 0, 128), "DRIVE.TABLE"));
    assert!(has(image(None, true, 0, 128), "DRIVE.TABLE"));
    assert!(has(vec![0u8; 8192], "DRIVE.FS"));
    assert!(drive::inspect(Cursor::new(vec![0u8; 10])).is_err());
    assert_eq!(drive::format_hint("/dev/sdx1"), "mkfs -t ext3 -I 128 -m 0 /dev/sdx1");
}

#[test]
fn hostile_images_never_panic() {
    let base = image(Some(0x83), true, 0, 128);
    let mut seed = 0x2545_F491u32;
    for i in 0..300usize {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let mut d = base.clone();
        let at = seed as usize % d.len();
        d[at] ^= 1 << (i % 8);
        // Partition start pointing far beyond the image, and huge block-size exponents.
        if i % 3 == 0 {
            d[446 + 8..446 + 12].copy_from_slice(&seed.to_le_bytes());
        }
        d.truncate((seed as usize / 5) % (d.len() + 1));
        assert!(std::panic::catch_unwind(|| drive::inspect(Cursor::new(d))).is_ok());
    }
}

#[test]
fn real_file_systems() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("drive-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (tool, args, want, inode) in [
        ("mkfs.ext3", &["-q", "-F", "-I", "128"][..], FileSystem::Ext3, 128),
        ("mkfs.ext2", &["-q", "-F", "-I", "128"][..], FileSystem::Ext2, 128),
        ("mkfs.ext4", &["-q", "-F"][..], FileSystem::Ext4, 256),
    ] {
        let img = dir.join(format!("{tool}.img"));
        std::fs::write(&img, vec![0u8; 8 << 20]).unwrap();
        let Ok(st) = Command::new(tool).args(args).arg(&img).status() else {
            eprintln!("skipped: {tool} is not installed");
            continue;
        };
        assert!(st.success(), "{tool}");
        let r = drive::inspect(std::fs::File::open(&img).unwrap()).unwrap();
        assert_eq!((r.file_system, r.inode_size), (want, Some(inode)), "{tool}");
        assert_eq!(r.table, Table::None);
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("drive-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &std::path::Path, rel: &str, body: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, body).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).unwrap();
}

fn chmod_dirs(root: &std::path::Path) {
    for e in walk(root) {
        if e.is_dir() {
            std::fs::set_permissions(&e, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    std::fs::set_permissions(root, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn walk(root: &std::path::Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(root).unwrap().flatten() {
        out.push(e.path());
        if e.path().is_dir() {
            out.extend(walk(&e.path()));
        }
    }
    out
}

const MAP: &str = "<AssetMap><AssetList><Asset><ChunkList><Chunk><Path>video.mxf</Path></Chunk></ChunkList></Asset></AssetList></AssetMap>";

/// ISDCF Doc 3, 4.2: an MBR covers 2 TB at most.
#[test]
fn a_drive_over_two_terabytes_is_reported() {
    let dir = scratch("size");
    let img = dir.join("big.img");
    let mut d = image(Some(0x83), true, 0, 128);
    d.truncate(2048 * 512 + 4096);
    std::fs::write(&img, &d).unwrap();
    let f = std::fs::OpenOptions::new().write(true).open(&img).unwrap();
    f.set_len((1u64 << 32) * 512 + 512).unwrap();
    let r = drive::inspect(std::fs::File::open(&img).unwrap()).unwrap();
    assert!(r.findings.iter().any(|f| f.starts_with("DRIVE.SIZE")), "{:?}", r.findings);
    f.set_len((1u64 << 32) * 512).unwrap();
    let r = drive::inspect(std::fs::File::open(&img).unwrap()).unwrap();
    assert!(!r.findings.iter().any(|f| f.starts_with("DRIVE.SIZE")), "{:?}", r.findings);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// ISDCF Doc 3, 4.3: the suggested commands.
#[test]
fn the_suggested_commands_are_the_ones_of_doc_3() {
    assert_eq!(drive::partition_hint("/dev/sdX"), ["parted -s /dev/sdX mklabel msdos", "parted -s -a optimal /dev/sdX mkpart primary 0% 100%"]);
    assert_eq!(drive::format_hint("/dev/sdX1"), "mkfs -t ext3 -I 128 -m 0 /dev/sdX1");
}

/// ISDCF Doc 3, 7.3: the root's ASSETMAP.xml, then its ASSETMAP, end the search.
#[test]
fn a_root_asset_map_ends_the_search() {
    let root = scratch("root");
    put(&root, "ASSETMAP.xml", MAP);
    put(&root, "ASSETMAP", MAP);
    put(&root, "Trailer/ASSETMAP", MAP);
    chmod_dirs(&root);
    let s = drive::scan_content(&root).unwrap();
    assert_eq!(s.maps.len(), 1);
    assert_eq!((s.maps[0].dir.as_os_str().is_empty(), s.maps[0].kind), (true, MapKind::Smpte));
    assert!(s.findings.iter().any(|f| f.starts_with("DRIVE.ROOTMAP") && f.contains("Trailer")), "{:?}", s.findings);
    std::fs::remove_file(root.join("ASSETMAP.xml")).unwrap();
    let s = drive::scan_content(&root).unwrap();
    assert_eq!((s.maps.len(), s.maps[0].kind), (1, MapKind::Interop));
    std::fs::remove_dir_all(&root).unwrap();
}

/// ISDCF Doc 3, 7.3 (a) to (d): top-level directories in name order, `lost+found` and `RECYCLER`
/// skipped, SMPTE before Interop in one directory, nested directories not searched, and a mixed
/// Interop and SMPTE drive finds both.
#[test]
fn a_mixed_interop_and_smpte_drive_finds_both() {
    let root = scratch("mixed");
    put(&root, "MySMPTETrailer1/ASSETMAP.xml", MAP);
    put(&root, "MyInteropTrailer1/ASSETMAP", MAP);
    put(&root, "Both/ASSETMAP", MAP);
    put(&root, "Both/ASSETMAP.xml", MAP);
    put(&root, "lost+found/ASSETMAP", MAP);
    put(&root, "RECYCLER/ASSETMAP.xml", MAP);
    put(&root, "NoMap/readme.txt", "x");
    put(&root, "Outer/Inner/ASSETMAP.xml", MAP);
    put(&root, "stray.txt", "x");
    chmod_dirs(&root);
    let s = drive::scan_content(&root).unwrap();
    let got: Vec<(String, MapKind)> = s.maps.iter().map(|m| (m.dir.display().to_string(), m.kind)).collect();
    assert_eq!(got, [("Both".into(), MapKind::Smpte), ("MyInteropTrailer1".into(), MapKind::Interop), ("MySMPTETrailer1".into(), MapKind::Smpte)]);
    assert_eq!(s.findings, Vec::<String>::new());
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn a_drive_without_an_asset_map_is_reported() {
    let root = scratch("nomap");
    put(&root, "Movie/video.mxf", "x");
    chmod_dirs(&root);
    let s = drive::scan_content(&root).unwrap();
    assert!(s.maps.is_empty());
    assert!(s.findings.iter().any(|f| f.starts_with("DRIVE.NOMAP")), "{:?}", s.findings);
    std::fs::remove_dir_all(&root).unwrap();
}

/// ISDCF Doc 3, 7.3: a map in a top-level directory must not refer to another one.
#[test]
fn an_asset_map_that_leaves_its_directory_is_reported() {
    let root = scratch("reference");
    put(&root, "A/ASSETMAP.xml", MAP);
    put(&root, "B/ASSETMAP.xml", "<AssetMap><Path>../A/video.mxf</Path><Path>/etc/x</Path><Path>sub/ok.mxf</Path></AssetMap>");
    chmod_dirs(&root);
    let s = drive::scan_content(&root).unwrap();
    let refs: Vec<&String> = s.findings.iter().filter(|f| f.starts_with("DRIVE.REFERENCE")).collect();
    assert_eq!(refs.len(), 2, "{:?}", s.findings);
    assert!(refs.iter().all(|f| f.contains("\"B\"")), "{refs:?}");
    std::fs::remove_dir_all(&root).unwrap();
}

/// ISDCF Doc 3, section 5: files readable by other users, directories readable and searchable.
#[test]
fn files_and_directories_other_users_cannot_read_are_reported() {
    let root = scratch("perm");
    put(&root, "A/ASSETMAP.xml", MAP);
    put(&root, "A/sub/video.mxf", "x");
    chmod_dirs(&root);
    assert_eq!(drive::scan_content(&root).unwrap().findings, Vec::<String>::new());
    std::fs::set_permissions(root.join("A/sub/video.mxf"), std::fs::Permissions::from_mode(0o600)).unwrap();
    std::fs::set_permissions(root.join("A/sub"), std::fs::Permissions::from_mode(0o750)).unwrap();
    let s = drive::scan_content(&root).unwrap();
    let perms: Vec<&String> = s.findings.iter().filter(|f| f.starts_with("DRIVE.PERMISSION")).collect();
    assert_eq!(perms.len(), 2, "{:?}", s.findings);
    assert!(perms.iter().any(|f| f.contains("video.mxf") && f.contains("file")));
    assert!(perms.iter().any(|f| f.contains("sub") && f.contains("directory")));
    std::fs::remove_dir_all(&root).unwrap();
}
