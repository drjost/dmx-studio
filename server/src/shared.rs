//! Cheap copies of the engine (ADR-0128) and tables that are built once per
//! change of the show (ADR-0129): the parts of the show that change only by a
//! command are shared between the engine and the copy that reports are built
//! from, and each change gives them a new generation.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};
use std::ops::{Deref, DerefMut};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

static GENERATION: AtomicU64 = AtomicU64::new(1);

/// A value that copies share until one of them changes it.
#[derive(Debug, Default)]
pub(crate) struct Shared<T> {
    value: Arc<T>,
    generation: u64,
}

impl<T> Shared<T> {
    /// A number that is different after every change; 0 for the empty value
    /// it started with.
    pub(crate) fn generation(&self) -> u64 {
        self.generation
    }
}

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Shared {
            value: self.value.clone(),
            generation: self.generation,
        }
    }
}

impl<T: PartialEq> PartialEq for Shared<T> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<T> From<T> for Shared<T> {
    fn from(value: T) -> Self {
        Shared {
            value: Arc::new(value),
            generation: GENERATION.fetch_add(1, Ordering::Relaxed),
        }
    }
}

impl<T> Deref for Shared<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.value
    }
}

impl<T: Clone> DerefMut for Shared<T> {
    fn deref_mut(&mut self) -> &mut T {
        self.generation = GENERATION.fetch_add(1, Ordering::Relaxed);
        Arc::make_mut(&mut self.value)
    }
}

impl<'a, T> IntoIterator for &'a Shared<T>
where
    &'a T: IntoIterator,
{
    type Item = <&'a T as IntoIterator>::Item;
    type IntoIter = <&'a T as IntoIterator>::IntoIter;

    fn into_iter(self) -> Self::IntoIter {
        self.value.as_ref().into_iter()
    }
}

impl<'a, T: Clone> IntoIterator for &'a mut Shared<T>
where
    &'a mut T: IntoIterator,
{
    type Item = <&'a mut T as IntoIterator>::Item;
    type IntoIter = <&'a mut T as IntoIterator>::IntoIter;

    fn into_iter(self) -> Self::IntoIter {
        self.deref_mut().into_iter()
    }
}

/// A quick hasher for the short keys of the mix, such as a fixture and one
/// of its attributes; the keys come from the show, not from strangers.
#[derive(Clone, Copy, Default)]
pub(crate) struct KeyHasher(u64);

impl KeyHasher {
    fn add(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

impl Hasher for KeyHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.add(u64::from(byte));
        }
    }

    fn write_u16(&mut self, n: u16) {
        self.add(u64::from(n));
    }

    fn write_u32(&mut self, n: u32) {
        self.add(u64::from(n));
    }

    fn write_u64(&mut self, n: u64) {
        self.add(n);
    }

    fn write_usize(&mut self, n: usize) {
        self.add(n as u64);
    }

    fn write_isize(&mut self, n: isize) {
        self.add(n as u64);
    }
}

/// A map with [`KeyHasher`].
pub(crate) type KeyMap<K, V> = HashMap<K, V, BuildHasherDefault<KeyHasher>>;

/// A set with the quick hasher.
pub(crate) type KeySet<K> = HashSet<K, BuildHasherDefault<KeyHasher>>;

#[cfg(test)]
mod tests {
    use super::*;

    // @req NFR-102, FR-1184
    #[test]
    fn a_copy_keeps_its_value_and_a_change_gives_a_new_generation() {
        let mut list: Shared<Vec<u8>> = vec![1].into();
        let copy = list.clone();
        assert_eq!(copy.generation(), list.generation());

        list.push(2);

        assert_eq!(*copy, [1]);
        assert_eq!(*list, [1, 2]);
        assert_ne!(copy.generation(), list.generation());
    }
}
