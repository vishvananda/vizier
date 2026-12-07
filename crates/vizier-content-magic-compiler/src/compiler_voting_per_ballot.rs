//! Council's dilemma uses completed ballots, rather than winning alternatives.

#[path = "compiler_voting_per_ballot_lower.rs"]
mod lowering;
pub(crate) use lowering::lower;

#[cfg(test)]
#[path = "compiler_voting_per_ballot_tests.rs"]
pub(crate) mod tests;
