//! Shared outcomes and revision advancement for retained evaluated requests.

use vizier_core::PlayerId;

use crate::game::command::faulted;
use crate::game::in_flight::{InFlightAction, InFlightStage};
use crate::game::{EngineFault, MagicEngine, MagicOutcome};
use crate::state::ProgramEvaluation;

/// Preserve an evaluated group's explicit outcome across either
/// an immediate commit or a restored work-slice commit.
pub(super) fn committed_outcome(engine: &MagicEngine, outcome: MagicOutcome) -> MagicOutcome {
    if matches!(outcome, MagicOutcome::Committed(_))
        && (engine.in_flight.as_ref().is_some_and(|cursor| {
            matches!(
                cursor.stage,
                InFlightStage::ReplacementChoice {
                    proposal: crate::game::in_flight::RuleReplacementProposal::TokenCreation { .. }
                        | crate::game::in_flight::RuleReplacementProposal::Destruction { .. }
                        | crate::game::in_flight::RuleReplacementProposal::DeathZoneMove { .. },
                    ..
                }
            ) || super::destruction::current_choice(engine, cursor.subject.object()).is_some()
        }) || super::object_selection::pending(engine)
            || super::discard::revealed_choice_pending(engine)
            || super::damage::pending(engine)
            || super::devour::pending(engine)
            || crate::game::miracle::draw::pending(engine)
            || (crate::game::dredge::in_pack(engine)
                && engine
                    .in_flight
                    .as_ref()
                    .and_then(|cursor| cursor.evaluation.as_ref())
                    .is_some_and(|evaluation| evaluation.pending_draw().is_some()))
            || engine.in_flight.as_ref().is_some_and(|cursor| {
                cursor
                    .subject
                    .object_opt()
                    .is_some_and(|object| super::cipher::pending(engine, object))
            })
            || engine
                .in_flight
                .as_ref()
                .is_some_and(|cursor| super::bounded_draws::progress(cursor).is_some())
            || super::bidding::pending(engine).is_some()
            || super::entry_integer::pending(engine)
            || super::clash::pending(engine)
            || super::called_coins::pending(engine)
            || super::outside_card::pending(engine)
            || super::recruit::pending(engine)
            || super::basic_land_search::pending(engine)
            || super::mana_payment::current(engine).is_some()
            || engine.in_flight.as_ref().is_some_and(|cursor| {
                super::modal_counter_payment::position(engine, cursor).is_some()
            })
            || super::draw_cast::instruction(engine).is_some()
            || super::resource_payment::pending(engine)
            || super::venture::pending(engine)
            || engine.in_flight.as_ref().is_some_and(|cursor| {
                matches!(cursor.stage, InFlightStage::ProliferateChoice { .. })
                    && cursor.evaluation.as_ref().is_some_and(|evaluation| {
                        evaluation
                            .continuation
                            .state
                            .captures
                            .contains_key(&vizier_rules::PROLIFERATE_TOTAL_CAPTURE)
                    })
            })
            || super::explore::pending(engine)
            || super::cloak_subset::pending(engine)
            || super::region_card_move::pending(engine)
            || super::library_top::pending(engine)
            || super::public_library_piles::current(engine).is_some()
            || super::scry::pending(engine)
            || engine
                .in_flight
                .as_ref()
                .is_some_and(super::commander::active)
            || super::coordinated_land_selection::pending(engine))
    {
        pending_outcome(
            engine,
            engine
                .in_flight
                .as_ref()
                .expect("committed evaluated group"),
        )
    } else {
        outcome
    }
}

pub(super) fn continue_choice(
    engine: &mut MagicEngine,
    player: PlayerId,
    stage: InFlightStage,
    evaluation: ProgramEvaluation,
    retain_answers: bool,
) -> MagicOutcome {
    let Some(mut cursor) = engine.in_flight.clone() else {
        return faulted(EngineFault::InvalidInFlightCursor);
    };
    if let Err(error) = cursor.continue_evaluated_choice(player, stage, evaluation, retain_answers)
    {
        return faulted(error);
    }
    engine.in_flight = Some(cursor);
    pending_outcome(
        engine,
        engine.in_flight.as_ref().expect("evaluated choice cursor"),
    )
}

pub(in crate::game) fn pending_outcome(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> MagicOutcome {
    let player = cursor.decision_player;
    match &cursor.stage {
        InFlightStage::Targets { groups, .. } => {
            MagicOutcome::Suspended(crate::game::PendingTargetDecision {
                id: cursor.decision,
                player,
                authority: engine.decision_authority(player).unwrap_or(player),
                spell: cursor.subject.object(),
                expected_revision: cursor.decision_revision,
                groups: groups.clone(),
            })
        }
        InFlightStage::PlayerChoice {
            candidates,
            purpose,
        } if *purpose == crate::game::in_flight::PlayerChoicePurpose::Clash
            || super::public_library_piles::current(engine).is_some() =>
        {
            MagicOutcome::Suspended(crate::game::PendingTargetDecision {
                id: cursor.decision,
                player,
                authority: engine.decision_authority(player).unwrap_or(player),
                spell: cursor.subject.object(),
                expected_revision: cursor.decision_revision,
                groups: vec![crate::game::player_choice::pending_group(candidates)],
            })
        }
        InFlightStage::EntryValues(_) if super::entry_integer::pending(engine) => engine
            .pending_entry_value_decision()
            .unwrap_or(MagicOutcome::Faulted(EngineFault::InvalidInFlightCursor)),
        InFlightStage::Payment(_) => MagicOutcome::SuspendedPayment(
            engine
                .pending_payment()
                .expect("validated evaluated payment"),
        ),
        InFlightStage::Variables { variables, .. } => {
            MagicOutcome::SuspendedVariables(crate::game::PendingVariableDecision {
                id: cursor.decision,
                player,
                authority: engine.decision_authority(player).unwrap_or(player),
                spell: cursor.subject.object(),
                expected_revision: cursor.decision_revision,
                variables: variables.clone(),
            })
        }
        InFlightStage::VentureChoice { options } => {
            MagicOutcome::SuspendedVenture(crate::PendingVentureDecision {
                id: cursor.decision,
                player,
                authority: engine.decision_authority(player).unwrap_or(player),
                expected_revision: cursor.decision_revision,
                options: options.clone(),
            })
        }
        InFlightStage::ValueChoice { .. } => MagicOutcome::SuspendedValueChoice(
            crate::game::value_choice::pending(engine, cursor).expect("validated scalar decision"),
        ),
        InFlightStage::CoinFlipDecision { .. } => MagicOutcome::SuspendedValueChoice(
            crate::game::value_choice::pending(engine, cursor).expect("validated coin decision"),
        ),
        InFlightStage::ObjectChoice { candidates, .. } => {
            MagicOutcome::SuspendedObjectChoice(crate::game::PendingObjectChoiceDecision {
                id: cursor.decision,
                player,
                authority: engine.decision_authority(player).unwrap_or(player),
                source: cursor.subject.object(),
                expected_revision: cursor.decision_revision,
                candidates: candidates.clone(),
            })
        }
        InFlightStage::DamageOrder { options, .. } => {
            MagicOutcome::SuspendedDamageOrder(crate::game::PendingDamageOrderDecision {
                id: cursor.decision,
                player,
                authority: engine.decision_authority(player).unwrap_or(player),
                expected_revision: cursor.decision_revision,
                options: options
                    .iter()
                    .map(|option| crate::game::PendingDamageInterceptionOption {
                        id: option.id,
                        kind: option.kind,
                        source: option.source,
                        share: option.share(),
                    })
                    .collect(),
            })
        }
        InFlightStage::ComponentChoice {
            source, candidates, ..
        } => MagicOutcome::SuspendedComponent(crate::game::PendingComponentDecision {
            id: cursor.decision,
            player,
            authority: engine.decision_authority(player).unwrap_or(player),
            source: *source,
            expected_revision: cursor.decision_revision,
            candidates: candidates.clone(),
        }),
        InFlightStage::ObjectGroupChoice {
            source,
            kind,
            minimum,
            maximum,
            ordered,
            candidates,
        } => MagicOutcome::SuspendedObjectGroup(crate::game::PendingObjectGroupDecision {
            id: cursor.decision,
            player,
            authority: engine.decision_authority(player).unwrap_or(player),
            source: *source,
            expected_revision: cursor.decision_revision,
            kind: *kind,
            minimum: *minimum,
            maximum: *maximum,
            ordered: *ordered,
            candidates: candidates.clone(),
        }),
        InFlightStage::ProliferateChoice { objects, players } => {
            MagicOutcome::SuspendedProliferate(crate::game::PendingProliferateDecision {
                id: cursor.decision,
                player,
                authority: engine.decision_authority(player).unwrap_or(player),
                expected_revision: cursor.decision_revision,
                candidates: objects.clone(),
                players: players.clone(),
            })
        }
        InFlightStage::ReplacementChoice { options, .. } => {
            MagicOutcome::SuspendedReplacement(crate::game::PendingReplacementDecision {
                id: cursor.decision,
                player,
                authority: engine.decision_authority(player).unwrap_or(player),
                expected_revision: cursor.decision_revision,
                options: options.clone(),
            })
        }
        InFlightStage::DiscardPlacementChoice { source, cards } => {
            MagicOutcome::SuspendedDiscardPlacement(crate::game::PendingDiscardPlacementDecision {
                id: cursor.decision,
                player,
                authority: engine.decision_authority(player).unwrap_or(player),
                source: *source,
                expected_revision: cursor.decision_revision,
                cards: cards.clone(),
            })
        }
        _ => faulted(EngineFault::InvalidInFlightChoices),
    }
}
