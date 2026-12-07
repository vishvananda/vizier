//! Compile-enforced variant coverage for codec round-trip matrices.

use std::collections::BTreeSet;

/// Names every variant without a wildcard. A new variant fails to compile at
/// the use site until it is named, and the matrix then fails until covered.
macro_rules! variant_names {
    ($name:ident, $all:ident, $value:ty, { $($pattern:pat => $flag:ident),+ $(,)? }) => {
        const $all: &[&str] = &[$(stringify!($flag)),+];

        fn $name(value: &$value) -> &'static str {
            match value {
                $($pattern => stringify!($flag),)+
            }
        }
    };
}
pub(crate) use variant_names;

pub(crate) fn assert_covered(family: &str, all: &[&str], seen: &BTreeSet<&str>) {
    let missing: Vec<_> = all.iter().filter(|name| !seen.contains(*name)).collect();
    assert!(
        missing.is_empty(),
        "{family} variants without a round-trip fixture: {missing:?}"
    );
}
