//! Game-neutral engine kernel.
//!
//! This crate holds the match-state substrate that every game module shares:
//! identities, regions, turns, effects, recipient knowledge and projections.
//! Types are generic over game vocabulary; zone-change procedures use state
//! access and rule-hook traits so each game retains its own state storage.
//! Magic's rules module is the first production consumer. Nothing in this
//! crate may name a concept of one game.

pub mod attachment;
pub mod boundary;
pub mod combat;
pub mod command;
pub mod component_join;
pub mod continuation;
pub mod continuation_work;
pub mod cost;
pub mod cost_adjustments;
pub mod cost_options;
mod cost_record;
pub mod counter;
pub mod counter_cost;
pub mod counter_designation;
pub mod counter_move;
pub mod counter_state;
pub mod creation_attachment;
pub mod creation_batch;
pub mod damage;
pub mod damage_interception;
pub mod decision_batch;
pub mod designation;
pub mod designation_expiration;
pub mod designation_unique;
pub mod destruction;
pub mod draw;
pub mod effect;
pub mod effect_order;
pub mod exclusive_designation;
pub mod hand_selection;
pub mod ids;
pub mod incarnation;
pub mod life_change;
pub mod life_drain;
pub mod life_gain;
pub mod mode_selection;
pub mod object_copy;
pub mod object_cost;
pub mod object_cost_threshold;
pub mod payment;
pub mod payment_contribution;
pub mod payment_plan;
pub mod payment_record;
pub mod payment_sources;
pub mod payment_spend;
pub mod prevention;
pub mod priority;
pub mod producer_optimization;
pub mod producer_plan;
pub mod projection;
pub mod query_aggregate;
pub mod query_distinct;
pub mod query_scan;
pub mod recipient;
pub mod record;
pub mod record_lifecycle;
pub mod region;
pub mod region_inspection;
pub mod region_inspection_many;
pub mod region_reorder;
pub mod region_top;
pub mod region_visibility;
pub mod relation;
pub mod remove_all_counters;
pub mod search_selection;
pub mod state_based;
pub mod target;
pub mod target_filter;
pub mod target_relation;
pub mod temporary_move;
pub mod transition;
pub mod trigger;
pub mod turn;
pub mod uniqueness;
pub mod usage;
pub mod bidding;
pub mod voting;
pub mod work;

pub use region::{SemanticContainerHandle, SemanticLocation, SemanticRegionHandle};

#[cfg(test)]
mod boundary_tests;
#[cfg(test)]
mod combat_tests;
#[cfg(test)]
mod continuation_tests;
#[cfg(test)]
mod payment_equivalence_tests;
#[cfg(test)]
mod payment_tests;
#[cfg(test)]
mod state_based_tests;

#[cfg(test)]
mod payment_spend_tests;

#[cfg(test)]
mod counter_delta_tests;

#[cfg(test)]
mod decision_batch_tests;

#[cfg(test)]
mod payment_plan_tests;

#[cfg(test)]
mod usage_tests;

#[cfg(test)]
mod target_tests;
