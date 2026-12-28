#![allow(
    clippy::wildcard_imports,
    reason = "test harness mirrors the former characteristics module namespace"
)]

use std::borrow::Cow;
use vizier_content_magic::CardTypeChangeMode;

use crate::state::characteristics::permanent_condition::graveyard_count::is_permanent_card;
use crate::state::characteristics::selected_count::count;
use crate::state::characteristics::vivid::*;
use crate::state::characteristics::{
    apply_card_type_change, apply_effect_operation, apply_selected_card_types, condition_text,
    memo, static_contribution, static_selector,
};
use crate::state::*;

mod artifact_count_tests;
mod copiable_abilities_tests;
mod creature_count_tests;
pub(crate) mod graveyard_count_tests;
mod land_count_tests;
mod land_types_tests;
mod living_metal_tests;
mod mana_symbols_tests;
mod memo_tests;
mod selected_count_tests;
mod source_graveyard_count_tests;
mod static_zones_tests;
mod switch_tests;
mod type_change_chosen_tests;
#[path = "virtuous_count_tests.rs"]
mod virtuous_tests;
mod vivid_tests;

pub(super) use land_types_tests::basic_land_replacement_obeys_ability_layers;
pub(super) use type_change_chosen_tests::chosen_type_replacement_keeps_noncreature_subtypes_and_other_characteristics;

pub(super) mod permanent_condition {
    pub(super) use super::super::engine_unit_tests::{
        hand_condition_tracks_control_and_current_zone_only,
        life_guard_tracks_current_controller_and_inclusive_threshold,
    };
    pub(super) use crate::state::characteristics::permanent_condition::*;

    pub(super) mod graveyard_count {
        pub(crate) use super::super::graveyard_count_tests as tests;
    }
}

pub(super) mod count_scaled {
    pub(super) use super::artifact_count_tests as tests;
}

pub(super) mod mana_symbols {
    pub(super) use super::mana_symbols_tests as tests;
}

pub(super) mod selected_count {
    pub(super) use super::selected_count_tests as tests;
}

pub(super) mod vivid {
    pub(super) use super::vivid_tests as tests;
}

#[path = "../characteristics_tests.rs"]
mod tests;
