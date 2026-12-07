use super::speed;
use std::collections::{BTreeSet, VecDeque};

use vizier_core::{ArenaSlotSnapshot, EventSeq, GenerationalArena, StateRevision};
use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as wire};

use super::{
    WireError, decode_ability_definition_id, decode_band_id, decode_combat_id, decode_component_id,
    decode_counters, decode_designation, decode_entity, decode_game_id, decode_mana,
    decode_object_id, decode_player, decode_reference, decode_region_id, decode_rule_tag,
    decode_team_id, decode_trigger_id, decode_turn_id, decode_typed, encode_ability_definition_id,
    encode_band_id, encode_combat_id, encode_component_id, encode_counters, encode_designation,
    encode_entity, encode_game_id, encode_mana, encode_object_id, encode_player, encode_reference,
    encode_region_id, encode_rule_tag, encode_team_id, encode_trigger_id, encode_turn_id,
    encode_typed, required,
};
use crate::state::{
    AttackOrigin, AttackerAssignment, BlockOrigin, BlockStatus, BlockerAssignment,
    CombatDamageAssignment, CombatDamageRecipient, CombatStage, CombatState, DamageDivision,
    DamageStepKind, DamageStepState, DecisionAuthority, DefenderRef, FlowAddress, FlowScheduler,
    FlowStatus, GameFlowState, GameInt, InfluenceSnapshot, PendingTrigger, PhaseGrant, PhaseKind,
    PlayerParticipation, PlayerRegions, PlayerState, PlayerTurnUsage, PriorityState,
    RegionContainerState, RegionOrder, RegionScope, RegionState, ScheduledPart, StackState,
    StepKind, TeamParticipation, TeamState, Timestamp, TurnGrant, TurnMachineState,
    VisibilityPolicy, ZoneKind,
};

#[path = "topology_combat.rs"]
mod combat;
pub(crate) use combat::{decode_defender, encode_defender};
#[path = "topology_flow.rs"]
mod flow;
#[path = "topology_regions.rs"]
mod regions;
#[path = "topology_turn.rs"]
mod turn;

pub(crate) use combat::*;
pub(crate) use flow::*;
pub(crate) use regions::*;
pub(crate) use turn::*;
