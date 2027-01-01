//! Command fencing and private projection for scalar decisions.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::command::{faulted, rejected};
use super::in_flight::InFlightStage;
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    VisibleValueDecision,
};
use crate::state::DecisionValue;
use vizier_core::PlayerId;

#[path = "value_choice_partition.rs"]
mod partition;

pub(super) fn project(engine: &MagicEngine, viewer: PlayerId) -> Option<VisibleValueDecision> {
    let cursor = engine.in_flight.as_ref()?;
    // A card name choice as a permanent enters lists no candidate.
    let candidates = if matches!(
        super::entry_values::current_kind(engine, cursor),
        Some(vizier_content_magic::EntryValueKind::CardName(_))
    ) {
        &[]
    } else {
        scalar_candidates(&cursor.stage)?
    };
    let authority = engine.decision_authority(cursor.decision_player)?;
    if viewer != authority {
        return None;
    }
    let adjustment = super::resolution_evaluation::counter_adjustment::current_kind(cursor);
    let coin_call = super::resolution_evaluation::called_coins::current(cursor).is_some();
    let amounts = super::resolution_evaluation::chooses_amount(engine);
    let tap_state = staged_optional_tap_state(engine);
    let direction = candidates == [DecisionValue::VoteOption(0), DecisionValue::VoteOption(1)]
        && cursor
            .evaluation
            .as_ref()
            .and_then(|evaluation| engine.pack.verified_program(evaluation.program))
            .is_some_and(|(program, _)| {
                program
                    .captures
                    .contains(&vizier_content_magic::DIRECTION_CAPTURE)
                    || program.required_capabilities.contains(
                        &vizier_rules::Capability::CoreAction(
                            vizier_rules::ActionKind::RecordSourceDirection,
                        ),
                    )
            });
    let guess = if let Some(evaluation) = &cursor.evaluation
        && matches!(candidates.first(), Some(DecisionValue::Bool(_)))
    {
        super::resolution_evaluation::guess::question(engine, evaluation).ok()?
    } else {
        None
    };
    Some(VisibleValueDecision {
        id: cursor.decision,
        revision: cursor.decision_revision,
        subject: cursor.decision_player,
        authority,
        labels: candidates
            .iter()
            .map(|value| match value {
                // A vote names its options. A choice among instructions
                // numbers them in the printed order.
                DecisionValue::VoteOption(index) if direction => {
                    vizier_content_magic::SeatDirection::from_option(i64::from(*index))
                        .expect("two direction options")
                        .label()
                        .to_owned()
                }
                DecisionValue::VoteOption(index) if amounts => index.to_string(),
                DecisionValue::VoteOption(index) => {
                    super::resolution_evaluation::voting::option_label(engine, *index)
                        .or_else(|| super::resolution_evaluation::piles::label(engine, *index))
                        .unwrap_or_else(|| format!("Option {}", u32::from(*index) + 1))
                }
                DecisionValue::CardName(name) => engine
                    .pack
                    .catalog()
                    .registries
                    .card_names
                    .get(*name)
                    .map_or_else(String::new, |entry| entry.external_id.clone()),
                DecisionValue::CreatureType(subtype) => engine
                    .pack
                    .catalog()
                    .registries
                    .subtypes
                    .get(*subtype)
                    .map_or_else(String::new, |entry| entry.external_id.clone()),
                DecisionValue::Color(color) => format!("{color:?}"),
                DecisionValue::Bool(value) if guess.is_some() => {
                    guess.as_ref().expect("matched question").label(*value)
                }
                DecisionValue::Bool(value) if tap_state.is_some() => {
                    match (tap_state.expect("matched tap-state question"), *value) {
                        (0, true) => "Tap",
                        (0, false) => "Do not tap",
                        (1, true) => "Untap",
                        (1, false) => "Leave unchanged",
                        _ => unreachable!("only the two validated waits are named"),
                    }
                    .to_owned()
                }
                DecisionValue::Bool(value) if coin_call => {
                    if *value { "Heads" } else { "Tails" }.to_owned()
                }
                DecisionValue::Bool(value) if adjustment.is_some() => {
                    let kind = adjustment.expect("typed adjustment branch");
                    let direction = if *value { "Put" } else { "Remove" };
                    format!("{direction} one {} counter", counter_name(kind))
                }
                DecisionValue::Bool(false)
                    if super::resolution_evaluation::voting::pending(engine) =>
                {
                    "No vote".to_owned()
                }
                DecisionValue::Bool(value) => {
                    super::resolution_evaluation::public_library_piles::label(engine, *value)
                        .or_else(|| partition::label(engine, *value))
                        .unwrap_or_else(|| if *value { "Yes" } else { "No" }.to_owned())
                }
                DecisionValue::BasicLandType(land_type) => land_type.oracle_name().to_owned(),
                DecisionValue::CounterKind(id) => counter_name(*id),
                DecisionValue::LandType(land_type) => land_type.oracle_name().to_owned(),
                DecisionValue::CardType(card_type) => card_type.oracle_name().to_owned(),
                DecisionValue::Player(player) => format!("Player {}", player.0),
            })
            .collect(),
        candidates: candidates.to_vec(),
    })
}

/// Recognize the exact generic two-wait optional tap-state tail. Labels are
/// derived from the verified program and retained staged wait, never a card
/// identity or an untrusted caller-supplied prompt.
fn staged_optional_tap_state(engine: &MagicEngine) -> Option<u32> {
    use vizier_rules::{ActionKind, DecisionKind, Operation, SelectorKind};
    let evaluation = engine.in_flight.as_ref()?.evaluation.as_ref()?;
    let (program, _) = engine.pack.verified_program(evaluation.program)?;
    if vizier_rules::choice_prefix::waiting_positions(program)?.len() != 2 {
        return None;
    }
    let [
        ..,
        Operation::ConstBool {
            out: tapped,
            value: true,
        },
        Operation::ConstBool {
            out: untapped,
            value: false,
        },
        Operation::Select {
            out: first_options,
            selector: SelectorKind::BooleanOptions,
            inputs: first_inputs,
            maximum: 2,
        },
        Operation::Choose {
            out: first,
            player: first_player,
            options: first_chosen,
            kind: DecisionKind::Boolean,
            continuation_slot: first_slot,
            maximum: 1,
        },
        Operation::If {
            condition: first_condition,
            then_operations: tap,
            else_operations: other,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let [
        Operation::ApplyAction {
            kind: ActionKind::SetObjectTapped,
            inputs: tap_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = tap.as_slice()
    else {
        return None;
    };
    let [target, tap_value] = tap_inputs.as_slice() else {
        return None;
    };
    let [
        Operation::Select {
            out: second_options,
            selector: SelectorKind::BooleanOptions,
            inputs: second_inputs,
            maximum: 2,
        },
        Operation::Choose {
            out: second,
            player: second_player,
            options: second_chosen,
            kind: DecisionKind::Boolean,
            continuation_slot: second_slot,
            maximum: 1,
        },
        Operation::If {
            condition: second_condition,
            then_operations: untap,
            else_operations: unchanged,
        },
    ] = other.as_slice()
    else {
        return None;
    };
    let [
        Operation::ApplyAction {
            kind: ActionKind::SetObjectTapped,
            inputs: untap_inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = untap.as_slice()
    else {
        return None;
    };
    if !first_inputs.is_empty()
        || !second_inputs.is_empty()
        || first_options != first_chosen
        || second_options != second_chosen
        || first_player != second_player
        || first == second
        || first_slot == second_slot
        || first != first_condition
        || second != second_condition
        || tap_value != tapped
        || untap_inputs.as_slice() != [*target, *untapped]
        || !unchanged.is_empty()
    {
        return None;
    }
    let progress = super::resolution_evaluation::resolution_progress(engine)?;
    (progress.wait < 2).then_some(progress.wait)
}

pub(super) fn counter_name(id: crate::state::CounterKindId) -> String {
    vizier_content_magic::CounterKind::ALL
        .iter()
        .find(|kind| super::source_counter::kind_id(**kind) == id)
        .map_or_else(
            || format!("Counter {}", id.0),
            |kind| kind.source_name().to_owned(),
        )
}

pub(super) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    if matches!(
        engine.in_flight.as_ref().map(|cursor| &cursor.stage),
        Some(InFlightStage::CoinFlipDecision { .. })
    ) {
        return super::coin_flip_life_stakes::resume(engine, meta, command);
    }
    let MagicCommand::ChooseValue {
        decision_id,
        decision_revision,
        value,
    } = command
    else {
        return faulted(EngineFault::DecisionRouting);
    };
    let (key, _) = match engine.stored_resume(meta, &command) {
        Ok(found) => found,
        Err(outcome) => return *outcome,
    };
    if let Err(code) = engine.validate_meta(meta) {
        return rejected(code);
    }
    let Some(cursor) = engine.in_flight.clone() else {
        return rejected(CommandRejection::NoPendingDecision);
    };
    let InFlightStage::ValueChoice { candidates } = &cursor.stage else {
        return rejected(CommandRejection::IllegalObjectDecision);
    };
    if !cursor.matches_resume_meta(meta)
        || cursor.decision_player != meta.player
        || cursor.decision != decision_id
        || cursor.decision_revision != decision_revision
        || cursor.validate_fence_in(engine).is_err()
        || !candidates.contains(&value)
    {
        return rejected(CommandRejection::IllegalObjectDecision);
    }
    let outcome = if super::resolution_each_player_ante::is_pending(engine, &cursor) {
        super::resolution_each_player_ante::resume(engine, &cursor, value)
    } else {
        super::resolution_evaluation::resume_value(engine, meta, &cursor, value)
    };
    engine.record_resumed_outcome(key, meta, command, outcome)
}

impl MagicEngine {
    #[must_use]
    pub fn pending_value_decision(&self) -> Option<super::PendingValueDecision> {
        pending(self, self.in_flight.as_ref()?)
    }
}

pub(super) fn pending(
    engine: &MagicEngine,
    cursor: &super::in_flight::InFlightAction,
) -> Option<super::PendingValueDecision> {
    if let Some(vizier_content_magic::EntryValueKind::CardName(_)) =
        super::entry_values::current_kind(engine, cursor)
    {
        return Some(super::entry_values::name_choice::decision(
            cursor,
            engine.decision_authority(cursor.decision_player)?,
        ));
    }
    let candidates = scalar_candidates(&cursor.stage)?;
    Some(super::PendingValueDecision {
        id: cursor.decision,
        player: cursor.decision_player,
        authority: engine.decision_authority(cursor.decision_player)?,
        source: cursor.subject.object(),
        expected_revision: cursor.decision_revision,
        candidates: candidates.to_vec(),
    })
}

fn scalar_candidates(stage: &InFlightStage) -> Option<&[DecisionValue]> {
    const FLIP: &[DecisionValue] = &[DecisionValue::Bool(false), DecisionValue::Bool(true)];
    match stage {
        InFlightStage::ValueChoice { candidates } => Some(candidates),
        InFlightStage::CoinFlipDecision { .. } => Some(FLIP),
        InFlightStage::EntryValues(_)
        | InFlightStage::TriggerOrder { .. }
        | InFlightStage::Modes { .. }
        | InFlightStage::Variables { .. }
        | InFlightStage::Targets { .. }
        | InFlightStage::ObjectChoice { .. }
        | InFlightStage::PlayerChoice { .. }
        | InFlightStage::TapStateChoice { .. }
        | InFlightStage::TextWordChoice { .. }
        | InFlightStage::ManaAbilityChoice { .. }
        | InFlightStage::DamageOrder { .. }
        | InFlightStage::ReplacementChoice { .. }
        | InFlightStage::ObjectGroupChoice { .. }
        | InFlightStage::VentureChoice { .. }
        | InFlightStage::ProliferateChoice { .. }
        | InFlightStage::ComponentChoice { .. }
        | InFlightStage::DiscardPlacementChoice { .. }
        | InFlightStage::Payment(_) => None,
    }
}
