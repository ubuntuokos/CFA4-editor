//! `dcp.drive.scan` (ISDCF-07): a read-only check of a DCP delivery drive against ISDCF Doc 3.
//! `root` is the mounted drive: the content is found with the Doc 3 section 7.3 algorithm and
//! checked for asset map references that leave their directory and for permissions other users
//! cannot read. `image` (optional) is the disk image or the block device, opened read-only: its
//! partition table and ext file system are checked (MBR, one 0x83 partition, ext2/ext3, 128 byte
//! inodes, at most 2 TB). Nothing is written and no program is run; the commands that would
//! format a drive are only shown.

use std::path::Path;

use serde_json::{Value, json};

use cfa4_cinema_pkg::drive::{self, FileSystem, MapKind, Table};

use crate::commands::{CommandSpec, always, bad, str_p};
use crate::{Result, Session};

/// Schema id of the answer.
pub const SCHEMA: &str = "cfa4-dcp-drive/1";

fn table(t: Table) -> &'static str {
    match t {
        Table::Mbr => "mbr",
        Table::Gpt => "gpt",
        Table::None => "none",
    }
}

fn file_system(f: FileSystem) -> &'static str {
    match f {
        FileSystem::Ext2 => "ext2",
        FileSystem::Ext3 => "ext3",
        FileSystem::Ext4 => "ext4",
        FileSystem::Other => "other",
    }
}

fn scan(_: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "dcp.drive.scan";
    let root_arg = str_p(p, "root").ok_or_else(|| bad(cmd, "need `root` (the mounted drive)"))?;
    let root = Path::new(root_arg).canonicalize().map_err(|e| bad(cmd, format!("{root_arg}: {e}")))?;
    if !root.is_dir() {
        return Err(bad(cmd, format!("{root_arg}: not a folder")));
    }
    let content = drive::scan_content(&root).map_err(|e| bad(cmd, format!("{root_arg}: {e}")))?;
    let maps: Vec<Value> =
        content.maps.iter().map(|m| json!({"dir": m.dir.to_string_lossy(), "kind": if m.kind == MapKind::Smpte { "smpte" } else { "interop" }})).collect();
    let mut findings = content.findings.clone();
    let mut device = Value::Null;
    if let Some(image) = str_p(p, "image") {
        let file = std::fs::File::open(image).map_err(|e| bad(cmd, format!("{image}: {e}")))?;
        let r = drive::inspect(file).map_err(|e| bad(cmd, format!("{image}: {e}")))?;
        findings.extend(r.findings.iter().cloned());
        device = json!({
            "table": table(r.table), "partitions": r.partitions.len(), "fileSystem": file_system(r.file_system),
            "inodeSize": r.inode_size, "blockSize": r.block_size,
            "formatCommands": [drive::partition_hint("/dev/sdX")[0], drive::partition_hint("/dev/sdX")[1], drive::format_hint("/dev/sdX1")],
        });
    }
    Ok(json!({"schema": SCHEMA, "root": root.to_string_lossy(), "maps": maps, "device": device, "findings": findings, "ok": findings.is_empty()}))
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: "dcp.drive.scan",
        label: "Check DCP Delivery Drive",
        menu: &[],
        shortcut: None,
        params: r#"{"root":str,"image":str?}"#,
        enabled: always,
        run: scan,
        journal: false,
        named: crate::commands::NamedKeys::NONE,
    }]
}

#[cfg(test)]
mod tests;
