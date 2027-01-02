//! The path policy: every file the render node touches lies inside one root folder.
//!
//! The editor names a file by a relative path ("slice-3.mov"); the node never takes an absolute path,
//! a parent step, a drive letter, a backslash or a NUL from the other side (R2.4, R8.6). Existing
//! components must not be symbolic links, and the joined path is checked against the canonical root,
//! so a link placed inside the root cannot lead out of it.

use std::fmt;
use std::path::{Component, Path, PathBuf};

/// Longest relative path accepted, in bytes.
pub const MAX_PATH_BYTES: usize = 1024;
/// Longest single name accepted, in bytes.
pub const MAX_NAME_BYTES: usize = 255;

#[derive(Debug, PartialEq, Eq)]
pub enum PolicyError {
    Empty,
    TooLong,
    Absolute,
    ParentStep,
    BadCharacter,
    Link,
    Outside,
    Root(String),
}

impl fmt::Display for PolicyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("empty path"),
            Self::TooLong => f.write_str("path too long"),
            Self::Absolute => f.write_str("absolute paths are refused"),
            Self::ParentStep => f.write_str("a parent step (..) is refused"),
            Self::BadCharacter => f.write_str("the path holds a forbidden character"),
            Self::Link => f.write_str("a symbolic link in the path is refused"),
            Self::Outside => f.write_str("the path leaves the node folder"),
            Self::Root(why) => write!(f, "node folder: {why}"),
        }
    }
}

impl std::error::Error for PolicyError {}

/// The folder a node works in, and the only place it reads or writes.
#[derive(Debug, Clone)]
pub struct PathPolicy {
    root: PathBuf,
}

impl PathPolicy {
    /// `root` must exist and is stored in canonical form.
    pub fn new(root: &Path) -> Result<Self, PolicyError> {
        let root = root.canonicalize().map_err(|e| PolicyError::Root(e.to_string()))?;
        if !root.is_dir() {
            return Err(PolicyError::Root("not a folder".into()));
        }
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The full path for `relative`, or the reason it is refused. The file need not exist yet.
    pub fn resolve(&self, relative: &str) -> Result<PathBuf, PolicyError> {
        if relative.is_empty() {
            return Err(PolicyError::Empty);
        }
        if relative.len() > MAX_PATH_BYTES {
            return Err(PolicyError::TooLong);
        }
        if relative.chars().any(|c| c == '\0' || c == '\\' || c.is_control()) {
            return Err(PolicyError::BadCharacter);
        }
        let bytes = relative.as_bytes();
        if bytes.get(1) == Some(&b':') {
            return Err(PolicyError::Absolute); // a drive letter
        }
        let mut full = self.root.clone();
        for component in Path::new(relative).components() {
            match component {
                Component::Normal(name) => {
                    if name.len() > MAX_NAME_BYTES {
                        return Err(PolicyError::TooLong);
                    }
                    full.push(name);
                    if let Ok(meta) = std::fs::symlink_metadata(&full)
                        && meta.file_type().is_symlink()
                    {
                        return Err(PolicyError::Link);
                    }
                }
                Component::CurDir => {}
                Component::ParentDir => return Err(PolicyError::ParentStep),
                Component::RootDir | Component::Prefix(_) => return Err(PolicyError::Absolute),
            }
        }
        if full == self.root || !full.starts_with(&self.root) {
            return Err(PolicyError::Outside);
        }
        Ok(full)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy() -> (tempfile::TempDir, PathPolicy) {
        let dir = tempfile::tempdir().unwrap();
        let policy = PathPolicy::new(dir.path()).unwrap();
        (dir, policy)
    }

    #[test]
    fn plain_and_nested_names_stay_inside() {
        let (_d, p) = policy();
        assert!(p.resolve("slice-1.mov").unwrap().starts_with(p.root()));
        assert!(p.resolve("job/a/slice-2.mov").unwrap().starts_with(p.root()));
        assert!(p.resolve("./x.mov").is_ok());
    }

    #[test]
    fn escapes_are_refused() {
        let (_d, p) = policy();
        assert_eq!(p.resolve(""), Err(PolicyError::Empty));
        assert_eq!(p.resolve("/etc/passwd"), Err(PolicyError::Absolute));
        assert_eq!(p.resolve("../x"), Err(PolicyError::ParentStep));
        assert_eq!(p.resolve("a/../../x"), Err(PolicyError::ParentStep));
        assert_eq!(p.resolve("a\\b"), Err(PolicyError::BadCharacter));
        assert_eq!(p.resolve("a\0b"), Err(PolicyError::BadCharacter));
        assert_eq!(p.resolve("C:x"), Err(PolicyError::Absolute));
        assert_eq!(p.resolve("."), Err(PolicyError::Outside));
        assert_eq!(p.resolve(&"a".repeat(MAX_PATH_BYTES + 1)), Err(PolicyError::TooLong));
        assert_eq!(p.resolve(&"a".repeat(MAX_NAME_BYTES + 1)), Err(PolicyError::TooLong));
    }

    #[test]
    fn a_link_inside_the_folder_cannot_lead_out() {
        let (d, p) = policy();
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), d.path().join("evil")).unwrap();
        assert_eq!(p.resolve("evil/x.mov"), Err(PolicyError::Link));
        assert_eq!(p.resolve("evil"), Err(PolicyError::Link));
    }
}
