//! Known public stored-choice records. Arbitrary designation tags and event-count
//! lifetimes remain unsupported, rather than copying private scalar/register data.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::convert::Infallible;

use super::semantic_history::History;
use super::{
    SemanticCostSource, SemanticEvent, SemanticObjectReference, SemanticTimestamp, SemanticTurn,
    SimulationError,
};
use crate::MagicEngine;
use crate::state::{DesignationState, Duration, ObjectReference, TurnIdRef, TypedValue};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SemanticDesignationHandle(pub u64);

pub type SemanticStoredValue = TypedValue<SemanticObjectReference, Infallible>;
/// Unit game/flow fields mean the graph's explicitly selected active scope.
pub type SemanticDuration =
    Duration<SemanticObjectReference, SemanticTimestamp, SemanticEvent, SemanticTurn, (), ()>;
pub type SemanticDesignation = DesignationState<
    SemanticDesignationHandle,
    SemanticStoredValue,
    SemanticCostSource,
    SemanticTimestamp,
    SemanticDuration,
>;

impl<H> crate::SemanticObjectState<H> {
    /// This public choice belongs to one battlefield incarnation, even
    /// when that incarnation appears as a retained snapshot.
    #[must_use]
    pub fn last_player_record_is_valid(&self) -> bool {
        let rule = SemanticCostSource::Rule(crate::state::LAST_CHOSEN_PLAYER_RULE);
        let mut records = self
            .designations
            .iter()
            .filter(|row| row.kind == crate::state::LAST_CHOSEN_PLAYER || row.source == rule);
        let Some(record) = records.next() else {
            return true;
        };
        self.permanent.is_some()
            && records.next().is_none()
            && record.kind == crate::state::LAST_CHOSEN_PLAYER
            && record.source == rule
            && record.slot == 0
            && record.duration == Duration::Permanent
            && match &record.value {
                TypedValue::Player(_) => true,
                TypedValue::Bool(_)
                | TypedValue::Integer(_)
                | TypedValue::Object(_)
                | TypedValue::AbilityDefinition(_)
                | TypedValue::BasicLandType(_)
                | TypedValue::CardDefinition(_)
                | TypedValue::CardName(_)
                | TypedValue::CreatureType(_)
                | TypedValue::CardType(_)
                | TypedValue::Color(_)
                | TypedValue::KeywordAbility(_)
                | TypedValue::Rule(_) => false,
                TypedValue::Component(never) => match *never {},
            }
    }
}

/// A use belongs to the recorded graveyard incarnation, even when that
/// incarnation is now one of the graph's public last-known witnesses.
pub(super) fn granted_activation(value: &SemanticDesignation) -> bool {
    value.kind == crate::game::activation::GRANTED_ACTIVATION_MARKER
        && value.slot == 0
        && matches!(value.value, TypedValue::AbilityDefinition(_))
        && matches!(value.source, SemanticCostSource::Object(_))
        && matches!(
            value.duration,
            Duration::UntilEndOfTurn(_) | Duration::WhileSource(_)
        )
}

pub(super) fn combat_opponent(value: &SemanticDesignation) -> bool {
    value.kind == crate::game::combat_opponents::MARKER
        && value.slot == 0
        && matches!(value.value, TypedValue::Object(_))
        && matches!(value.source, SemanticCostSource::Object(source) if value.value != TypedValue::Object(source))
        && matches!(value.duration, Duration::UntilEndOfTurn(_))
}

/// The planeswalker or battle that an attacker was declared to attack, beside
/// the record of its defending player.
pub(super) fn declared_permanent(value: &SemanticDesignation) -> bool {
    value.kind == crate::state::DECLARED_DEFENDER
        && matches!(
            value.slot,
            crate::game::player_relations::PLANESWALKER_ATTACKED
                | crate::game::player_relations::BATTLE_ATTACKED
        )
        && matches!(value.value, TypedValue::Object(_))
        && matches!(
            value.source,
            SemanticCostSource::Rule(crate::game::attack_eligibility::DECLARE_ATTACKERS)
        )
        && matches!(value.duration, Duration::UntilEndOfTurn(_))
}

/// The object that a permanent chose as it entered. It can have left since,
/// and then it is named as it last was (rule 608.2h).
pub(super) fn chosen_object(value: &SemanticDesignation) -> bool {
    value.kind == crate::state::CHOSEN_OBJECT_DESIGNATION
        && value.slot == 0
        && matches!(value.value, TypedValue::Object(_))
        && value.source == SemanticCostSource::Rule(crate::state::RuleTag(48))
        && value.duration == Duration::Permanent
}

/// A source of the mana that paid for the spell that a permanent was.
pub(super) fn mana_source(value: &SemanticDesignation) -> bool {
    value.kind == crate::game::casting_mana::MARKER
        && matches!(
            value.slot,
            crate::game::casting_mana::SOURCE_SLOT | crate::game::casting_mana::CONVOKED_SLOT
        )
        && matches!(value.value, TypedValue::Object(_))
        && value.source == SemanticCostSource::Rule(crate::game::casting_mana::RULE)
        && value.duration == Duration::Permanent
}

/// A mode that an ability of this object chose.
pub(super) fn chosen_mode(value: &SemanticDesignation) -> bool {
    value.kind == crate::game::modes_chosen::MARKER
        && matches!(value.value, TypedValue::AbilityDefinition(_))
        && matches!(value.source, SemanticCostSource::Object(_))
        && matches!(
            value.duration,
            Duration::UntilEndOfTurn(_) | Duration::Permanent
        )
}

pub(super) fn trigger_limit(value: &SemanticDesignation) -> bool {
    value.kind == crate::game::trigger_once_each_turn::MARKER
        && matches!(value.value, TypedValue::AbilityDefinition(_))
        && matches!(value.source, SemanticCostSource::Object(_))
        && matches!(
            value.duration,
            Duration::UntilEndOfTurn(_) | Duration::Permanent
        )
}

pub(super) fn validate(
    engine: &MagicEngine,
    values: &[DesignationState],
) -> Result<(), SimulationError> {
    use crate::game::phasing::{NEXT_TURN_PHASE_IN as PHASE_IN, PHASING_RULE};
    use crate::state::{
        BLOCKED_SINCE_UPKEEP_DESIGNATION as BLOCK_HISTORY,
        BLOCKED_THIS_TURN_DESIGNATION as BLOCKED_THIS_TURN,
        CHOSEN_BASIC_LAND_TYPE_DESIGNATION as LAND, CHOSEN_COLOR_DESIGNATION as COLOR,
        CHOSEN_INTEGER_DESIGNATION as INTEGER, CHOSEN_PLAYER_DESIGNATION as PLAYER,
        CLASS_LEVEL_DESIGNATION as CLASS, EXERTED_DESIGNATION as EXERTED,
        LAST_AVAILABLE_INFORMATION_DESIGNATION as INFORMATION, MONSTROUS_DESIGNATION as MONSTROUS,
        PREPARED_DESIGNATION as PREPARED, PREPARED_SOURCE_DESIGNATION as PREPARED_SOURCE,
    };

    if values.len() > 1024 {
        return Err(SimulationError::WorkBudget);
    }
    crate::state::validate_designation_graph(&engine.state, engine.state.active_game_id(), values)
        .map_err(|_| SimulationError::InvalidObservation)?;
    crate::state::validate_designation_content(engine.pack.catalog(), values)
        .map_err(|_| SimulationError::InvalidObservation)?;
    if values
        .iter()
        .any(|value| value.kind == crate::game::attachment_information::INFORMATION)
    {
        crate::game::attachment_information::snapshots(values)
            .map_err(|_| SimulationError::InvalidObservation)?;
    }
    let mut direction_seen = false;
    let mut linked = false;
    let mut last_player = false;
    for value in values {
        if value.kind == crate::game::attack_direction::CHOICE
            && std::mem::replace(&mut direction_seen, true)
        {
            return Err(SimulationError::InvalidObservation);
        }
        let preparation = value.slot == 0
            && value.duration == Duration::Permanent
            && value.source
                == crate::state::RulesSource::Rule(crate::game::prepared::PREPARATION_RULE);
        if crate::state::perpetual::is_record(value.kind)
            || crate::state::perpetual::is_entry_form(value)
        {
            continue;
        }
        let supported = match &value.value {
            TypedValue::BasicLandType(_) => value.kind == LAND,
            TypedValue::Color(_) => value.kind == COLOR,
            TypedValue::CreatureType(_) => {
                value.kind == crate::state::CHOSEN_CREATURE_TYPE_DESIGNATION
                    || (value.kind == crate::game::prowl_history::ENTITLEMENT
                        && value.slot == 0
                        && matches!(value.duration, Duration::UntilEndOfTurn(_))
                        && value.source
                            == crate::state::RulesSource::Rule(crate::game::prowl::RULE))
            }
            TypedValue::CardType(_) => value.kind == crate::state::CHOSEN_CARD_TYPE_DESIGNATION,
            TypedValue::CardName(_) => value.kind == crate::state::CHOSEN_CARD_NAME_DESIGNATION,
            TypedValue::Integer(level) => {
                ((value.kind == crate::state::CAST_ORIGIN_DESIGNATION
                    || value.kind == crate::game::cast_record::STATED_CAST_ORIGIN)
                    && crate::game::cast_record::valid_origin(level.get())
                    && value.slot == 0
                    && value.duration == Duration::Permanent
                    && value.source
                        == crate::state::RulesSource::Rule(crate::game::cast_record::ORIGIN_RULE))
                    || (value.kind == crate::state::CAST_COSTS_DESIGNATION
                        && crate::game::cast_costs::valid_record(level.get())
                        && value.slot == 0
                        && value.duration == Duration::Permanent
                        && value.source
                            == crate::state::RulesSource::Rule(crate::game::cast_costs::RULE))
                    || (value.kind == crate::state::KICKER_DESIGNATION
                        && u32::try_from(level.get()).is_ok()
                        && value.slot == 0
                        && value.duration == Duration::Permanent
                        && value.source
                            == crate::state::RulesSource::Rule(crate::game::kicker_record::RULE))
                    || (value.kind == crate::state::CAST_X_DESIGNATION
                        && value.slot == 0
                        && value.duration == Duration::Permanent
                        && value.source
                            == crate::state::RulesSource::Rule(
                                crate::game::kicker_record::CAST_X_RULE,
                            ))
                    || (value.kind == crate::state::room_doors::ROOM_DOORS_DESIGNATION
                        && (0..=3).contains(&level.get())
                        && value.slot == 0
                        && value.duration == Duration::Permanent
                        && value.source
                            == crate::state::RulesSource::Rule(crate::state::room_doors::ROOM_RULE))
                    || value.kind == INTEGER
                    || (value.kind == MONSTROUS
                        && level.get() >= 0
                        && value.slot == 0
                        && value.duration == Duration::Permanent
                        && value.source
                            == crate::state::RulesSource::Rule(crate::state::RuleTag(70137)))
                    || (value.kind == crate::state::CHOSEN_ANCHOR_WORD_DESIGNATION
                        && value.slot == 0
                        && value.duration == Duration::Permanent)
                    || (value.kind == crate::state::ring::TEMPTATIONS
                        && level.get() > 0
                        && value.slot == 0
                        && value.duration == Duration::Permanent
                        && value.source
                            == crate::state::RulesSource::Rule(crate::state::ring::RULE))
                    || (value.kind == crate::game::casting_mana::MARKER
                        && value.duration == Duration::Permanent
                        && crate::game::casting_mana::valid_record(
                            &value.value,
                            value.slot,
                            &value.source,
                        ))
                    || (value.kind == CLASS
                        && u32::try_from(level.get()).is_ok()
                        && value.slot == 0
                        && value.duration == Duration::Permanent
                        && value.source
                            == crate::state::RulesSource::Rule(crate::state::RuleTag(716)))
            }
            TypedValue::Player(player) => {
                value.kind == PLAYER
                    || value.kind == crate::game::remembered_player::MARKER
                    || (value.kind == crate::state::LAST_CHOSEN_PLAYER
                        && !std::mem::replace(&mut last_player, true)
                        && value.slot == 0
                        && value.duration == Duration::Permanent
                        && value.source
                            == crate::state::RulesSource::Rule(
                                crate::state::LAST_CHOSEN_PLAYER_RULE,
                            )
                        && engine.player(*player).is_some())
                    || value.kind == BLOCK_HISTORY
                    || ((value.kind == crate::state::DECLARED_DEFENDER
                        || value.kind == crate::state::ATTACKED_PLAYER)
                        && value.slot == 0
                        && matches!(value.duration, Duration::UntilEndOfTurn(_))
                        && value.source
                            == crate::state::RulesSource::Rule(
                                crate::game::attack_eligibility::DECLARE_ATTACKERS,
                            ))
                    || (value.kind == EXERTED
                        && value.slot == 0
                        && value.source
                            == crate::state::RulesSource::Rule(crate::state::RuleTag(701_043))
                        && matches!(&value.duration, Duration::UntilNextStep { player, step: crate::state::StepKind::Upkeep, .. }
                            if value.value == TypedValue::Player(*player)))
                    || (value.kind == PHASE_IN
                        && value.slot == 0
                        && value.duration == Duration::Permanent
                        && value.source == crate::state::RulesSource::Rule(PHASING_RULE))
            }
            TypedValue::Bool(prepared) => {
                if crate::game::face_up_choice::is_record(value) {
                    continue;
                }
                if crate::state::commander::return_answer(value).is_some() {
                    continue;
                }
                if crate::game::attachment_information::valid_record(value) {
                    continue;
                }
                (value.kind == crate::state::initiative::DESIGNATION
                    && *prepared
                    && value.slot == 0
                    && value.duration == Duration::Permanent
                    && value.source
                        == crate::state::RulesSource::Rule(crate::state::initiative::RULE))
                    || (value.kind == crate::state::TRANSFORMED_AT_DESIGNATION
                        && *prepared
                        && value.slot == 0
                        && value.duration == Duration::Permanent
                        && value.source
                            == crate::state::RulesSource::Rule(crate::game::transform_guard::RULE))
                    || (value.kind == crate::game::attack_eligibility::COULD_ATTACK
                        && *prepared
                        && value.slot == 0
                        && matches!(value.duration, Duration::UntilEndOfTurn(_))
                        && value.source
                            == crate::state::RulesSource::Rule(
                                crate::game::attack_eligibility::DECLARE_ATTACKERS,
                            ))
                    || value.kind == BLOCKED_THIS_TURN
                    || (value.kind == crate::game::combat_casting_restriction::ATTACKED_DESIGNATION
                        && *prepared
                        && value.slot == 0
                        && matches!(value.duration, Duration::UntilEndOfCombat(_))
                        && value.source
                            == crate::state::RulesSource::Rule(
                                crate::game::combat_casting_restriction::RULE,
                            ))
                    || (value.kind == crate::state::enduring_story::DESIGNATION
                        && *prepared
                        && value.slot == 0
                        && value.duration == Duration::Permanent
                        && value.source
                            == crate::state::RulesSource::Rule(crate::state::enduring_story::RULE))
                    || (value.kind == crate::state::CITYS_BLESSING_DESIGNATION
                        && *prepared
                        && value.slot == 0
                        && value.duration == Duration::Permanent
                        && value.source
                            == crate::state::RulesSource::Rule(crate::game::ascend::RULE))
                    || (value.kind == crate::state::HARNESSED_DESIGNATION
                        && *prepared
                        && value.slot == 0
                        && value.duration == Duration::Permanent
                        && value.source
                            == crate::state::RulesSource::Rule(
                                crate::game::permanent_designation::HARNESS_RULE,
                            ))
                    || (value.kind == crate::state::SOLVED_DESIGNATION
                        && *prepared
                        && value.slot == 0
                        && value.duration == Duration::Permanent
                        && value.source == crate::state::RulesSource::Rule(crate::game::case::RULE))
                    || (value.kind == crate::state::RIOT_HASTE_DESIGNATION
                        && *prepared
                        && value.slot == 0
                        && value.duration == Duration::Permanent
                        && value.source
                            == crate::state::RulesSource::Rule(crate::state::RuleTag(702_136)))
                    || crate::game::attack_direction::read(value).is_some()
                    || (value.kind == crate::state::RENOWNED_DESIGNATION
                        && *prepared
                        && value.slot == 0
                        && value.duration == Duration::Permanent
                        && value.source
                            == crate::state::RulesSource::Rule(crate::state::RuleTag(702_112)))
                    || (value.kind == crate::state::MONARCH_DESIGNATION
                        && *prepared
                        && value.slot == 0
                        && value.duration == Duration::Permanent
                        && value.source
                            == crate::state::RulesSource::Rule(crate::game::monarch::RULE))
                    || (value.kind == crate::state::SUSPECTED_DESIGNATION
                        && *prepared
                        && value.slot == 0
                        && matches!(value.duration, Duration::WhileSource(_))
                        && value.source
                            == crate::state::RulesSource::Rule(crate::game::suspect::RULE))
                    || (value.kind == crate::game::freerunning::ENTITLEMENT
                        && *prepared
                        && value.slot == 0
                        && matches!(value.duration, Duration::UntilEndOfTurn(_))
                        && value.source
                            == crate::state::RulesSource::Rule(crate::game::freerunning::RULE))
                    || (value.kind == crate::game::spectacle::ENTITLEMENT
                        && *prepared
                        && value.slot == 0
                        && matches!(value.duration, Duration::UntilEndOfTurn(_))
                        && value.source
                            == crate::state::RulesSource::Rule(crate::game::spectacle::RULE))
                    || (value.kind == crate::state::MANA_HASTE_DESIGNATION
                        && *prepared
                        && value.slot == 0
                        && matches!(
                            value.duration,
                            Duration::Permanent | Duration::UntilEndOfTurn(_)
                        )
                        && value.source
                            == crate::state::RulesSource::Rule(crate::game::mana::MANA_HASTE_RULE))
                    || (value.kind == crate::state::SADDLED_DESIGNATION
                        && *prepared
                        && value.slot == 0
                        && matches!(value.duration, Duration::UntilEndOfTurn(_))
                        && value.source
                            == crate::state::RulesSource::Rule(crate::game::saddle::SADDLE_RULE))
                    || (value.kind == PREPARED && *prepared && preparation)
            }
            TypedValue::Object(reference) => {
                if crate::game::attachment_information::valid_record(value) {
                    continue;
                }
                (value.kind == crate::state::DECLARED_DEFENDER
                    && matches!(
                        value.slot,
                        crate::game::player_relations::PLANESWALKER_ATTACKED
                            | crate::game::player_relations::BATTLE_ATTACKED
                    )
                    && matches!(value.duration, Duration::UntilEndOfTurn(_))
                    && value.source
                        == crate::state::RulesSource::Rule(
                            crate::game::attack_eligibility::DECLARE_ATTACKERS,
                        ))
                    || (value.kind == crate::game::combat_opponents::MARKER
                        && value.slot == 0
                        && matches!(value.duration, Duration::UntilEndOfTurn(_))
                        && matches!(&value.source,crate::state::RulesSource::Object(source) if source != reference))
                    || (value.kind == crate::game::casting_mana::MARKER
                        && value.duration == Duration::Permanent
                        && crate::game::casting_mana::valid_record(
                            &value.value,
                            value.slot,
                            &value.source,
                        ))
                    || (value.kind == crate::state::CHOSEN_OBJECT_DESIGNATION
                        && value.slot == 0
                        && value.duration == Duration::Permanent
                        && value.source
                            == crate::state::RulesSource::Rule(crate::state::RuleTag(48)))
                    || (value.kind == crate::state::ring::BEARER
                        && matches!(reference, ObjectReference::Live(_))
                        && value.slot == 0
                        && value.duration == Duration::Permanent
                        && value.source
                            == crate::state::RulesSource::Rule(crate::state::ring::RULE))
                    || (value.duration == Duration::Permanent
                        && crate::state::exile_record::entry_rule(value.kind).is_some_and(|rule| {
                            value.source == crate::state::RulesSource::Rule(rule)
                        }))
                    || (matches!(reference, ObjectReference::LastKnown(_))
                        && (value.kind == INFORMATION
                            || (value.kind == PREPARED_SOURCE && preparation)))
            }
            TypedValue::AbilityDefinition(_) => {
                crate::game::ability_resolutions::per_ability_use(value.kind)
                    || value.kind == crate::game::remembered_player::MARKER
                    || (value.kind == crate::game::activation::GRANTED_ACTIVATION_MARKER
                        && value.slot == 0
                        && matches!(value.source, crate::state::RulesSource::Object(_))
                        && matches!(
                            value.duration,
                            Duration::UntilEndOfTurn(_) | Duration::WhileSource(_)
                        ))
                    || (value.kind == crate::game::modes_chosen::MARKER
                        && matches!(
                            value.duration,
                            Duration::UntilEndOfTurn(_) | Duration::Permanent
                        )
                        && matches!(value.source, crate::state::RulesSource::Object(_)))
                    || (value.kind == crate::game::trigger_once_each_turn::MARKER
                        && matches!(
                            value.duration,
                            Duration::UntilEndOfTurn(_) | Duration::Permanent
                        )
                        && matches!(value.source, crate::state::RulesSource::Object(_)))
                    || (value.kind == crate::game::craft_activated::USED
                        && value.slot == 0
                        && matches!(value.duration, Duration::UntilEndOfTurn(_))
                        && matches!(value.source, crate::state::RulesSource::Object(_)))
            }
            TypedValue::Component(_)
            | TypedValue::CardDefinition(_)
            | TypedValue::KeywordAbility(_)
            | TypedValue::Rule(_) => false,
        };
        linked |= value.kind == crate::game::remembered_player::MARKER;
        if !supported || matches!(value.duration, Duration::UntilEvent(_)) {
            return Err(SimulationError::IncompleteKnowledge);
        }
    }
    if linked && !crate::game::remembered_player::valid(engine.pack.catalog(), values) {
        return Err(SimulationError::InvalidObservation);
    }
    Ok(())
}

pub(super) fn duration(
    engine: &MagicEngine,
    value: &Duration,
    history: &mut History,
    mut reference: impl FnMut(&ObjectReference) -> Result<SemanticObjectReference, SimulationError>,
) -> Result<SemanticDuration, SimulationError> {
    let scope = match value {
        Duration::ForecastReveal { scope, .. }
        | Duration::UntilOccurrence { scope, .. }
        | Duration::UntilEndOfTurn(scope)
        | Duration::UntilEndOfCombat(scope) => Some(*scope),
        Duration::UntilNextTurn {
            game,
            flow,
            created_during,
            ..
        }
        | Duration::DuringNextTurn {
            game,
            flow,
            created_during,
            ..
        }
        | Duration::UntilNextStep {
            game,
            flow,
            created_during,
            ..
        } => Some(TurnIdRef {
            game: *game,
            flow: *flow,
            turn: *created_during,
        }),
        Duration::Permanent
        | Duration::UntilControllerUntap(_)
        | Duration::WhileSource(_)
        | Duration::WhileSourceControlled(_)
        | Duration::MiracleReveal { .. }
        | Duration::WhileSourceRemainsTapped { .. }
        | Duration::UntilEvent(_)
        | Duration::Uses(_) => None,
    }
    .map(|scope| {
        if scope.game != engine.state.active_game_id() || scope.flow != engine.active_flow_id() {
            return Err(SimulationError::IncompleteKnowledge);
        }
        Ok(TurnIdRef {
            game: (),
            flow: (),
            turn: history.turn(scope.turn)?,
        })
    })
    .transpose()?;
    let epoch = match value {
        Duration::WhileSourceRemainsTapped {
            tap_state_epoch, ..
        } => Some(history.timestamp(*tap_state_epoch)?),
        Duration::Permanent
        | Duration::UntilEndOfTurn(_)
        | Duration::UntilEndOfCombat(_)
        | Duration::UntilNextTurn { .. }
        | Duration::UntilNextStep { .. }
        | Duration::UntilControllerUntap(_)
        | Duration::WhileSource(_)
        | Duration::UntilOccurrence { .. }
        | Duration::WhileSourceControlled(_)
        | Duration::DuringNextTurn { .. }
        | Duration::ForecastReveal { .. }
        | Duration::MiracleReveal { .. }
        | Duration::UntilEvent(_)
        | Duration::Uses(_) => None,
    };
    value.try_map_references(
        |source| reference(source),
        |_| epoch.ok_or(SimulationError::InvalidObservation),
        |_| Err(SimulationError::IncompleteKnowledge),
        |_, _, _| scope.ok_or(SimulationError::InvalidObservation),
    )
}
