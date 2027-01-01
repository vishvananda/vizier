//! Contract tests for game modules on the engine kernel.
//!
//! Each check is a plain function that panics with a message when a game's
//! declaration breaks a kernel contract. A game module calls the checks from
//! its own tests, so a kernel change is proven against the contract here in
//! seconds and against each game only when that game's suite runs. The
//! reference module is the minimal game the kernel's own suite drives; it is
//! not a product and acquires no surface beyond these tests.

pub mod attachment;
#[cfg(test)]
mod bidding;
pub mod component_join;
#[cfg(test)]
mod continuation_suffix;
#[cfg(test)]
mod continuation_work;
#[cfg(test)]
mod cost_options;
pub mod counter;
#[cfg(test)]
mod counter_cost;
#[cfg(test)]
mod counter_cost_quantity;
#[cfg(test)]
mod counter_designation;
#[cfg(test)]
mod counter_move;
#[cfg(test)]
mod counter_state;
pub mod creation_attachment;
#[cfg(test)]
mod creation_batch;
pub mod designation;
#[cfg(test)]
mod designation_expiration;
#[cfg(test)]
mod destruction;
#[cfg(test)]
mod exclusive_designation;
#[cfg(test)]
mod hand_selection;
#[cfg(test)]
mod incarnation;
#[cfg(test)]
mod life_change;
pub mod life_drain;
#[cfg(test)]
mod life_gain;
#[cfg(test)]
mod mode_selection;
pub mod object_copy;
pub mod object_cost_threshold;
pub mod payment_contribution;
pub mod projection;
pub mod query_aggregate;
#[cfg(test)]
mod query_aggregate_sum;
pub mod query_distinct;
pub mod recipient;
pub mod reference;
pub mod reference_transition;
pub mod region;
#[cfg(test)]
mod region_inspection;
#[cfg(test)]
mod region_inspection_many;
#[cfg(test)]
mod region_reorder;
#[cfg(test)]
mod region_top;
#[cfg(test)]
mod region_visibility;
#[cfg(test)]
mod remove_all_counters;
pub mod repeated_cost;
pub mod search_selection;
#[cfg(test)]
mod temporary_move;
pub mod transition;
pub mod turn;
#[cfg(test)]
mod voting;
#[cfg(test)]
mod voting_per_ballot;

#[cfg(test)]
mod trigger_instances;
