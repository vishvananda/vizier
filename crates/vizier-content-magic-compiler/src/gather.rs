//! A collection of values that hold the card's syntax tree.
//!
//! Clippy's `needless_collect` walks the whole type of an iterator at each
//! `collect`. The syntax tree is recursive and the walk keeps no memory of
//! the types it has seen, so one call costs seconds. The lint does not see a
//! call of [`Gather::gather`]. Rust 1.101 has the repaired lint; this module
//! can go when the workspace uses it.

pub trait Gather: Iterator + Sized {
    fn gather<B: FromIterator<Self::Item>>(self) -> B {
        self.collect()
    }
}

impl<I: Iterator> Gather for I {}
