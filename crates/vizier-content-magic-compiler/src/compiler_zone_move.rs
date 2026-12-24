#[path = "compiler_zone_move_bounded.rs"]
mod bounded;
#[cfg(test)]
pub(crate) use bounded::tests::assert_bounded_return_contract;
#[cfg(test)]
#[path = "compiler_zone_move_library.rs"]
mod library;
#[cfg(test)]
pub(crate) use library::tests::assert_owner_library_top_contract;
#[path = "compiler_zone_move_nonland.rs"]
mod nonland;
#[cfg(feature = "oracle-grammar")]
pub(crate) use nonland::predicate as nonland_permanent_predicate;
#[cfg(test)]
pub(crate) use nonland::tests::assert_nonland_return_contract;
#[path = "compiler_zone_move_pair.rs"]
mod pair;
#[cfg(test)]
#[path = "compiler_zone_move_permanent_tests.rs"]
mod permanent_tests;
pub(super) use pair::lower as lower_pair;
#[cfg(test)]
pub(crate) use pair::tests::two_target_return_compiles_as_one_distinct_group_and_roundtrips;
#[cfg(test)]
pub(crate) use permanent_tests::assert_permanent_return_contract;
