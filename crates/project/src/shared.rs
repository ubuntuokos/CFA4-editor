//! [`Shared`]: a value shared between project snapshots until it is changed.
//!
//! The undo history keeps whole-project snapshots. Cloning a snapshot must not copy every track and
//! clip of a sequence, so the parts an edit does not touch are shared (`Arc`) and only the part an
//! edit changes is copied, when it is first changed (`Arc::make_mut`). Reading goes through
//! [`Deref`], changing through [`DerefMut`], so code that reads or edits a `Shared<T>` looks the same
//! as code that does so on a `T`.
//!
//! Careful: a `&mut` access to a shared value copies it, even when nothing is then changed. Reach a
//! value with `&mut` only to change it.

use std::ops::{Deref, DerefMut};
use std::sync::Arc;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A copy-on-write value: cloning shares it, the first `&mut` access to a shared one copies it.
pub struct Shared<T>(Arc<T>);

impl<T> Shared<T> {
    pub fn new(value: T) -> Self {
        Self(Arc::new(value))
    }
    /// Whether both are the same shared value (not merely equal).
    pub fn ptr_eq(a: &Self, b: &Self) -> bool {
        Arc::ptr_eq(&a.0, &b.0)
    }
    /// The address of the shared value, to tell snapshots apart.
    pub fn as_ptr(this: &Self) -> *const T {
        Arc::as_ptr(&this.0)
    }
    /// How many snapshots hold this value.
    pub fn strong_count(this: &Self) -> usize {
        Arc::strong_count(&this.0)
    }
}

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T> Deref for Shared<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: Clone> DerefMut for Shared<T> {
    fn deref_mut(&mut self) -> &mut T {
        Arc::make_mut(&mut self.0)
    }
}

impl<T> From<T> for Shared<T> {
    fn from(value: T) -> Self {
        Self::new(value)
    }
}

impl<T: Default> Default for Shared<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for Shared<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        (**self).fmt(f)
    }
}

impl<T: PartialEq> PartialEq for Shared<T> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || *self.0 == *other.0
    }
}

impl<T: Serialize> Serialize for Shared<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        (**self).serialize(s)
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Shared<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        T::deserialize(d).map(Self::new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clones_share_until_one_is_changed() {
        let mut a = Shared::new(vec![1, 2, 3]);
        let b = a.clone();
        assert!(Shared::ptr_eq(&a, &b));
        assert_eq!(Shared::strong_count(&a), 2);
        a.push(4); // first &mut access copies
        assert!(!Shared::ptr_eq(&a, &b));
        assert_eq!(*a, vec![1, 2, 3, 4]);
        assert_eq!(*b, vec![1, 2, 3], "the other snapshot is untouched");
        let p = Shared::as_ptr(&a);
        a.push(5); // already unshared: changed in place, no further copy
        assert_eq!(Shared::as_ptr(&a), p);
    }

    #[test]
    fn reading_does_not_copy() {
        let a = Shared::new(String::from("x"));
        let b = a.clone();
        let _ = a.len() + b.len();
        assert!(Shared::ptr_eq(&a, &b));
    }

    #[test]
    fn equality_is_by_value_and_serde_is_transparent() {
        let a = Shared::new(vec![1, 2]);
        let b = Shared::new(vec![1, 2]);
        assert!(!Shared::ptr_eq(&a, &b));
        assert_eq!(a, b);
        assert_eq!(serde_json::to_string(&a).unwrap(), "[1,2]");
        let c: Shared<Vec<i32>> = serde_json::from_str("[1,2]").unwrap();
        assert_eq!(c, a);
    }
}
