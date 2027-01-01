#![forbid(clippy::wildcard_enum_match_arm)]
//! Structured root actions. Handles are observation tokens, never object IDs.

#[path = "analysis_action_scalars.rs"]
mod scalars;
use vizier_core::PlayerId;
use vizier_magic::state::{GameInt, ModeId, VariableId};
use vizier_magic::{
    AnalysisHandle, SemanticTargetGroup, SimulationAction, SimulationActionKind, SimulationDamage,
    SimulationTarget, VisibleTriggeredManaSelection,
};
use vizier_protocol::vizier::analysis::v8 as wire;

use super::projection::mana_bonus;
use super::{
    WireError, WireErrorKind, decode_basic_land_type, decode_mana_pick,
    decode_text_word_substitution, encode_basic_land_type, encode_pick_combination,
    encode_pick_kind, encode_text_word_substitution,
};

fn encode_counter(pick: vizier_magic::SemanticCounterOffer) -> wire::CounterPayment {
    wire::CounterPayment {
        object: pick.object.0,
        kind: Some(vizier_protocol::vizier::mtg::v2::CounterKindId { value: pick.kind.0 }),
    }
}

fn decode_counter_kind(
    value: Option<vizier_protocol::vizier::mtg::v2::CounterKindId>,
) -> Result<vizier_magic::state::CounterKindId, WireError> {
    value
        .map(|kind| vizier_magic::state::CounterKindId(kind.value))
        .ok_or_else(|| WireError::new(WireErrorKind::InvalidDomain, "payment.counter.kind"))
}

fn encode_triggered_mana(
    accepted: &[vizier_magic::SemanticTriggeredManaSelection],
) -> vizier_protocol::vizier::mtg::v2::ManaTriggeredSelections {
    vizier_protocol::vizier::mtg::v2::ManaTriggeredSelections {
        accepted: accepted
            .iter()
            .map(|value| {
                mana_bonus::encode_option(&VisibleTriggeredManaSelection {
                    source: value.source.0,
                    ability: value.ability,
                    amount: value.amount,
                    produced_kind: value.produced_kind,
                })
            })
            .collect(),
    }
}

fn decode_triggered_mana(
    value: vizier_protocol::vizier::mtg::v2::ManaTriggeredSelections,
) -> Result<Vec<vizier_magic::SemanticTriggeredManaSelection>, WireError> {
    let mut seen = std::collections::BTreeSet::new();
    mana_bonus::decode_options(value.accepted)?
        .into_iter()
        .map(|choice| {
            if !seen.insert((choice.source, choice.ability)) {
                return Err(WireError::new(
                    WireErrorKind::InvalidDomain,
                    "analysis.triggered_mana",
                ));
            }
            Ok(vizier_magic::SemanticTriggeredManaSelection {
                source: AnalysisHandle(choice.source),
                ability: choice.ability,
                amount: choice.amount,
                produced_kind: choice.produced_kind,
            })
        })
        .collect()
}

pub(super) fn encode(value: &SimulationAction) -> wire::SimulationAction {
    use wire::simulation_action::Kind;
    let kind = match &value.kind {
        SimulationActionKind::ChooseVenture(option) => {
            Kind::ChooseVenture(super::client_venture::encode_option(*option))
        }
        SimulationActionKind::PlayLand(card) => Kind::PlayLand(card.0),
        SimulationActionKind::Cast(card) => Kind::Cast(card.0),
        SimulationActionKind::PlayBackFace(card) => Kind::PlayBackFace(card.0),
        SimulationActionKind::Attack {
            attacker_defenders,
            attackers,
            defender,
        } => Kind::Attack(wire::AttackAction {
            attacker_defenders: attacker_defenders
                .iter()
                .map(|(attacker, defender)| wire::AttackerDefender {
                    attacker: attacker.0,
                    defender: Some(super::analysis_abilities::encode_target(defender)),
                })
                .collect(),
            attackers: attackers.iter().map(|card| card.0).collect(),
            defender: defender.0,
        }),
        SimulationActionKind::Block(assignments) => Kind::Block(wire::BlockAction {
            assignments: assignments
                .iter()
                .map(|(blocker, attacker)| wire::SimulationBlocker {
                    blocker: blocker.0,
                    attacker: attacker.0,
                })
                .collect(),
        }),
        SimulationActionKind::Damage(assignments) => Kind::Damage(wire::DamageAction {
            assignments: assignments.iter().map(encode_damage).collect(),
        }),
        SimulationActionKind::SelectCards(cards) => Kind::SelectCards(wire::CardHandles {
            cards: cards.iter().map(|card| card.0).collect(),
        }),
        SimulationActionKind::ChooseDiscardPlacement(cards) => {
            Kind::ChooseDiscardPlacement(wire::CardHandles {
                cards: cards.iter().map(|card| card.0).collect(),
            })
        }
        SimulationActionKind::PaySource {
            source,
            ordinal,
            mana,
            counters_removed,
            sacrifice,
            accepted,
        } => Kind::PaySource(wire::ManaAction {
            source: source.0,
            ordinal: *ordinal,
            mana: encode_pick_kind(*mana),
            mana_combination: encode_pick_combination(*mana),
            sacrifice: sacrifice.map(|handle| handle.0),
            counters_removed: *counters_removed,
            triggered_mana: accepted.as_deref().map(encode_triggered_mana),
        }),
        SimulationActionKind::PaySpecial(effect) => Kind::PaySpecial(effect.0),
        SimulationActionKind::ActivateSpecialMana(effect) => Kind::ActivateSpecialMana(effect.0),
        SimulationActionKind::ActivateMana {
            source,
            ordinal,
            mana,
            accepted,
        } => Kind::ActivateMana(wire::ManaAction {
            source: source.0,
            ordinal: *ordinal,
            mana: encode_pick_kind(*mana),
            mana_combination: encode_pick_combination(*mana),
            sacrifice: None,
            counters_removed: None,
            triggered_mana: accepted.as_deref().map(encode_triggered_mana),
        }),
        SimulationActionKind::ActivateAbility { source, ordinal } => {
            Kind::ActivateAbility(wire::AbilityAction {
                source: source.0,
                ordinal: *ordinal,
            })
        }
        SimulationActionKind::ChooseTarget(target) => {
            Kind::ChooseTarget(super::analysis_abilities::encode_target(target))
        }
        SimulationActionKind::CancelTarget => Kind::CancelTarget(wire::EmptyAction {}),
        SimulationActionKind::CommitPayment => Kind::CommitPayment(wire::EmptyAction {}),
        SimulationActionKind::SpendFloating(unit) => Kind::SpendFloating(*unit),
        SimulationActionKind::CancelPayment => Kind::CancelPayment(wire::EmptyAction {}),
        SimulationActionKind::PayAlternativeLife => Kind::PayAlternativeLife(wire::EmptyAction {}),
        SimulationActionKind::Teamwork => Kind::Teamwork(wire::EmptyAction {}),
        SimulationActionKind::Bargain => Kind::Bargain(wire::EmptyAction {}),
        SimulationActionKind::Kick => Kind::Kick(wire::EmptyAction {}),
        SimulationActionKind::KickSecond => Kind::KickSecond(wire::EmptyAction {}),
        SimulationActionKind::Replicate(ability) => Kind::Replicate(ability.index()),
        SimulationActionKind::Buyback => Kind::Buyback(wire::EmptyAction {}),
        SimulationActionKind::Splice { source, ordinal } => Kind::Splice(wire::AbilityAction {
            source: source.0,
            ordinal: *ordinal,
        }),
        SimulationActionKind::Pay(selection) => Kind::Pay(wire::PaymentAction {
            assist_player: selection.assist_player.map(|player| player.0),
            assist_amount: selection.assist_amount,
            phyrexian_life: selection.phyrexian_life,
            sources: selection
                .sources
                .iter()
                .map(|source| wire::ManaAction {
                    source: source.source.0,
                    ordinal: source.ordinal,
                    mana: encode_pick_kind(source.mana),
                    mana_combination: encode_pick_combination(source.mana),
                    sacrifice: source.sacrifice.map(|handle| handle.0),
                    counters_removed: source.counters_removed,
                    triggered_mana: selection
                        .triggered_mana
                        .get(&source.source)
                        .map(|accepted| encode_triggered_mana(accepted)),
                })
                .collect(),
            floating: selection.floating.clone(),
            floating_assignments: selection
                .floating_assignments
                .iter()
                .map(|assignment| wire::FloatingManaAssignment {
                    pick: assignment.pick,
                    requirement: assignment.requirement.0,
                })
                .collect(),
            sacrifices: selection.sacrifices.iter().map(|card| card.0).collect(),
            counters: selection
                .counters
                .iter()
                .copied()
                .map(encode_counter)
                .collect(),
            special_sources: selection
                .special_sources
                .iter()
                .map(|effect| effect.0)
                .collect(),
        }),
        SimulationActionKind::Pass => Kind::Pass(wire::EmptyAction {}),
        SimulationActionKind::ChooseStartingPlayer { on_play } => {
            Kind::ChooseStartingPlayer(*on_play)
        }
        SimulationActionKind::Keep => Kind::Keep(wire::EmptyAction {}),
        SimulationActionKind::Mulligan => Kind::Mulligan(wire::EmptyAction {}),
        SimulationActionKind::ChooseVariables(values) => {
            Kind::ChooseVariables(wire::VariablesAction {
                variables: values
                    .iter()
                    .map(|(variable, value)| wire::VariableAssignment {
                        variable: variable.0,
                        value: value.get(),
                    })
                    .collect(),
            })
        }
        SimulationActionKind::ChooseModes(modes) => Kind::ChooseModes(wire::ModesAction {
            modes: modes.iter().map(|mode| mode.0).collect(),
        }),
        SimulationActionKind::ChooseProliferate { objects, players } => {
            Kind::ChooseProliferate(wire::ProliferateAction {
                objects: objects.iter().map(|h| h.0).collect(),
                players: players.iter().map(|p| p.0).collect(),
            })
        }
        SimulationActionKind::ChooseObject(card) => Kind::ChooseObject(card.0),
        SimulationActionKind::ChooseComponent(definition) => {
            Kind::ChooseComponentDefinition(definition.index())
        }
        SimulationActionKind::ChooseManaAbility {
            source,
            ordinal,
            mana,
        } => Kind::ChooseManaAbility(wire::ManaAction {
            source: source.0,
            ordinal: *ordinal,
            mana: encode_pick_kind(*mana),
            mana_combination: encode_pick_combination(*mana),
            triggered_mana: None,
            sacrifice: None,
            counters_removed: None,
        }),
        SimulationActionKind::SacrificeForPayment(card) => Kind::SacrificeForPayment(card.0),
        SimulationActionKind::RemoveCounterForPayment(pick) => {
            Kind::RemoveCounterForPayment(encode_counter(*pick))
        }
        SimulationActionKind::ChooseTappedState { target, tapped } => {
            Kind::ChooseTappedState(wire::TappedStateAction {
                target: target.0,
                tapped: *tapped,
            })
        }
        SimulationActionKind::ChooseBasicLandType(land_type) => {
            Kind::ChooseBasicLandType(encode_basic_land_type(*land_type))
        }
        SimulationActionKind::ChooseBoolean(value) => Kind::ChooseBoolean(*value),
        SimulationActionKind::ChooseScalar(value) => {
            Kind::ChooseScalar(super::decision_value::encode(*value))
        }
        SimulationActionKind::ChooseTextWord {
            target,
            substitution,
        } => Kind::ChooseTextWord(wire::TextWordAction {
            target: target.0,
            substitution: Some(encode_text_word_substitution(*substitution)),
        }),
        SimulationActionKind::ChooseDamageInterception(option) => {
            Kind::ChooseDamageInterception(*option)
        }
        SimulationActionKind::ChooseReplacement(option) => Kind::ChooseReplacement(*option),
        SimulationActionKind::OrderTriggers(order) => {
            Kind::OrderTriggers(wire::TriggerOrderAction {
                order: order.clone(),
            })
        }
        SimulationActionKind::CancelChoice => Kind::CancelChoice(wire::EmptyAction {}),
        SimulationActionKind::ChooseTargets(groups) => {
            Kind::ChooseTargets(wire::TargetGroupsAction {
                groups: groups
                    .iter()
                    .map(|group| wire::TargetGroupSelection {
                        group: group.group_id,
                        targets: group
                            .targets
                            .iter()
                            .map(super::analysis_abilities::encode_target)
                            .collect(),
                        divisions: group.divisions.clone(),
                    })
                    .collect(),
            })
        }
    };
    wire::SimulationAction {
        player: value.player.0,
        kind: Some(kind),
    }
}

pub(super) fn decode(value: wire::SimulationAction) -> Result<SimulationAction, WireError> {
    use wire::simulation_action::Kind;
    let kind = match value.kind.ok_or(error(WireErrorKind::MissingField))? {
        Kind::ChooseVenture(option) => {
            SimulationActionKind::ChooseVenture(super::client_venture::decode_option(option)?)
        }
        Kind::PlayLand(card) => SimulationActionKind::PlayLand(handle(card)?),
        Kind::Cast(card) => SimulationActionKind::Cast(handle(card)?),
        Kind::ChooseProliferate(value) => decode_proliferate(value)?,
        Kind::PlayBackFace(card) => SimulationActionKind::PlayBackFace(handle(card)?),
        Kind::Attack(value) => SimulationActionKind::Attack {
            attacker_defenders: value
                .attacker_defenders
                .into_iter()
                .map(|choice| {
                    Ok((
                        handle(choice.attacker)?,
                        super::analysis_abilities::decode_target(super::required(
                            choice.defender,
                            "attack.defender",
                        )?)?,
                    ))
                })
                .collect::<Result<_, WireError>>()?,
            attackers: handles(value.attackers)?,
            defender: player(value.defender)?,
        },
        Kind::Block(value) => {
            check_count(value.assignments.len())?;
            SimulationActionKind::Block(
                value
                    .assignments
                    .into_iter()
                    .map(|pair| Ok((handle(pair.blocker)?, handle(pair.attacker)?)))
                    .collect::<Result<_, WireError>>()?,
            )
        }
        Kind::Damage(value) => {
            check_count(value.assignments.len())?;
            SimulationActionKind::Damage(
                value
                    .assignments
                    .into_iter()
                    .map(decode_damage)
                    .collect::<Result<_, WireError>>()?,
            )
        }
        Kind::SelectCards(value) => SimulationActionKind::SelectCards(handles(value.cards)?),
        Kind::ChooseDiscardPlacement(value) => {
            SimulationActionKind::ChooseDiscardPlacement(handles(value.cards)?)
        }
        Kind::PaySource(value) => SimulationActionKind::PaySource {
            source: handle(value.source)?,
            ordinal: value.ordinal,
            mana: decode_mana_pick(value.mana, value.mana_combination)?,
            accepted: value
                .triggered_mana
                .map(decode_triggered_mana)
                .transpose()?,
            sacrifice: value.sacrifice.map(handle).transpose()?,
            counters_removed: value.counters_removed,
        },
        Kind::PaySpecial(value) => SimulationActionKind::PaySpecial(effect_handle(value)?),
        Kind::ActivateSpecialMana(value) => {
            SimulationActionKind::ActivateSpecialMana(effect_handle(value)?)
        }
        Kind::ActivateMana(value)
            if value.sacrifice.is_some() || value.counters_removed.is_some() =>
        {
            return Err(error(WireErrorKind::InvalidDomain));
        }
        Kind::ActivateMana(value) => SimulationActionKind::ActivateMana {
            source: handle(value.source)?,
            ordinal: value.ordinal,
            mana: decode_mana_pick(value.mana, value.mana_combination)?,
            accepted: value
                .triggered_mana
                .map(decode_triggered_mana)
                .transpose()?,
        },
        Kind::ActivateAbility(value) => SimulationActionKind::ActivateAbility {
            source: handle(value.source)?,
            ordinal: value.ordinal,
        },
        Kind::ChooseTarget(value) => {
            SimulationActionKind::ChooseTarget(super::analysis_abilities::decode_target(value)?)
        }
        Kind::CancelTarget(_) => SimulationActionKind::CancelTarget,
        Kind::CommitPayment(_) => SimulationActionKind::CommitPayment,
        Kind::SpendFloating(unit) => SimulationActionKind::SpendFloating(unit),
        Kind::CancelPayment(_) => SimulationActionKind::CancelPayment,
        Kind::PayAlternativeLife(_) => SimulationActionKind::PayAlternativeLife,
        Kind::Teamwork(_) => SimulationActionKind::Teamwork,
        Kind::Bargain(_) => SimulationActionKind::Bargain,
        Kind::Kick(_) => SimulationActionKind::Kick,
        Kind::KickSecond(_) => SimulationActionKind::KickSecond,
        Kind::Replicate(ability) => {
            SimulationActionKind::Replicate(vizier_content_magic::AbilityDefId::from_index(ability))
        }
        Kind::Buyback(_) => SimulationActionKind::Buyback,
        Kind::Splice(value) => SimulationActionKind::Splice {
            source: handle(value.source)?,
            ordinal: value.ordinal,
        },
        Kind::Pay(value) => {
            check_count(value.sources.len())?;
            check_count(value.floating.len())?;
            check_count(value.floating_assignments.len())?;
            check_count(value.sacrifices.len())?;
            check_count(value.counters.len())?;
            check_count(value.special_sources.len())?;
            let mut triggered_mana = vizier_magic::SemanticPaymentTriggeredMana::new();
            SimulationActionKind::Pay(vizier_magic::SimulationPaymentSelection {
                assist_player: value.assist_player.map(PlayerId),
                assist_amount: value.assist_amount,
                phyrexian_life: value.phyrexian_life,
                sources: value
                    .sources
                    .into_iter()
                    .map(|source| {
                        let bound = handle(source.source)?;
                        if let Some(accepted) = source.triggered_mana {
                            let accepted = decode_triggered_mana(accepted)?;
                            if triggered_mana.insert(bound, accepted).is_some() {
                                return Err(WireError::new(
                                    WireErrorKind::InvalidDomain,
                                    "payment.triggered_mana",
                                ));
                            }
                        }
                        Ok(vizier_magic::SimulationManaActivation {
                            source: bound,
                            ordinal: source.ordinal,
                            mana: decode_mana_pick(source.mana, source.mana_combination)?,
                            sacrifice: source.sacrifice.map(handle).transpose()?,
                            counters_removed: source.counters_removed,
                        })
                    })
                    .collect::<Result<_, WireError>>()?,
                triggered_mana,
                floating: value.floating,
                floating_assignments: value
                    .floating_assignments
                    .into_iter()
                    .map(|assignment| vizier_magic::FloatingManaAssignment {
                        pick: assignment.pick,
                        requirement: vizier_magic::state::CostComponentId(assignment.requirement),
                    })
                    .collect(),
                sacrifices: handles(value.sacrifices)?,
                counters: value
                    .counters
                    .into_iter()
                    .map(|pick| {
                        Ok(vizier_magic::SemanticCounterOffer {
                            object: handle(pick.object)?,
                            kind: decode_counter_kind(pick.kind)?,
                        })
                    })
                    .collect::<Result<_, WireError>>()?,
                special_sources: value
                    .special_sources
                    .into_iter()
                    .map(effect_handle)
                    .collect::<Result<_, WireError>>()?,
            })
        }
        Kind::Pass(_) => SimulationActionKind::Pass,
        Kind::ChooseStartingPlayer(on_play) => {
            SimulationActionKind::ChooseStartingPlayer { on_play }
        }
        Kind::Keep(_) => SimulationActionKind::Keep,
        Kind::Mulligan(_) => SimulationActionKind::Mulligan,
        Kind::ChooseVariables(value) => scalars::variables(value)?,
        Kind::ChooseModes(value) => {
            check_count(value.modes.len())?;
            SimulationActionKind::ChooseModes(value.modes.into_iter().map(ModeId).collect())
        }
        Kind::ChooseObject(card) => SimulationActionKind::ChooseObject(handle(card)?),
        Kind::ChooseComponentDefinition(definition) => SimulationActionKind::ChooseComponent(
            vizier_content_magic::CardDefId::from_index(definition),
        ),
        Kind::ChooseManaAbility(value)
            if value.sacrifice.is_some()
                || value.counters_removed.is_some()
                || value.triggered_mana.is_some() =>
        {
            return Err(error(WireErrorKind::InvalidDomain));
        }
        Kind::ChooseManaAbility(value) => SimulationActionKind::ChooseManaAbility {
            source: handle(value.source)?,
            ordinal: value.ordinal,
            mana: decode_mana_pick(value.mana, value.mana_combination)?,
        },
        Kind::SacrificeForPayment(card) => SimulationActionKind::SacrificeForPayment(handle(card)?),
        Kind::RemoveCounterForPayment(pick) => {
            SimulationActionKind::RemoveCounterForPayment(vizier_magic::SemanticCounterOffer {
                object: handle(pick.object)?,
                kind: decode_counter_kind(pick.kind)?,
            })
        }
        Kind::ChooseTappedState(value) => SimulationActionKind::ChooseTappedState {
            target: handle(value.target)?,
            tapped: value.tapped,
        },
        Kind::ChooseBasicLandType(value) => SimulationActionKind::ChooseBasicLandType(
            decode_basic_land_type(value, "simulation.action.basic_land_type")?,
        ),
        Kind::ChooseBoolean(value) => SimulationActionKind::ChooseBoolean(value),
        Kind::ChooseScalar(value) => {
            SimulationActionKind::ChooseScalar(super::decision_value::decode(value)?)
        }
        Kind::ChooseTextWord(value) => SimulationActionKind::ChooseTextWord {
            target: handle(value.target)?,
            substitution: decode_text_word_substitution(
                value
                    .substitution
                    .ok_or(error(WireErrorKind::MissingField))?,
            )?,
        },
        Kind::ChooseDamageInterception(option) => {
            SimulationActionKind::ChooseDamageInterception(option)
        }
        Kind::ChooseReplacement(option) => SimulationActionKind::ChooseReplacement(option),
        Kind::OrderTriggers(value) => {
            check_count(value.order.len())?;
            SimulationActionKind::OrderTriggers(value.order)
        }
        Kind::CancelChoice(_) => SimulationActionKind::CancelChoice,
        Kind::ChooseTargets(value) => {
            check_count(value.groups.len())?;
            SimulationActionKind::ChooseTargets(
                value
                    .groups
                    .into_iter()
                    .map(|group| {
                        check_count(group.targets.len())?;
                        Ok(SemanticTargetGroup {
                            group_id: group.group,
                            divisions: group.divisions,
                            targets: group
                                .targets
                                .into_iter()
                                .map(super::analysis_abilities::decode_target)
                                .collect::<Result<_, WireError>>()?,
                        })
                    })
                    .collect::<Result<_, WireError>>()?,
            )
        }
    };
    Ok(SimulationAction {
        player: player(value.player)?,
        kind,
    })
}

pub(super) fn encode_damage(assignment: &SimulationDamage) -> wire::DamageAssignment {
    wire::DamageAssignment {
        source: assignment.source.0,
        target: Some(match assignment.target {
            SimulationTarget::Card(card) => wire::damage_assignment::Target::Card(card.0),
            SimulationTarget::Player(player) => wire::damage_assignment::Target::Player(player.0),
        }),
        amount: assignment.amount,
    }
}

pub(super) fn decode_damage(
    assignment: wire::DamageAssignment,
) -> Result<SimulationDamage, WireError> {
    if assignment.amount < 0 {
        return Err(error(WireErrorKind::InvalidId));
    }
    Ok(SimulationDamage {
        source: handle(assignment.source)?,
        target: match assignment
            .target
            .ok_or(error(WireErrorKind::MissingField))?
        {
            wire::damage_assignment::Target::Card(card) => SimulationTarget::Card(handle(card)?),
            wire::damage_assignment::Target::Player(id) => SimulationTarget::Player(player(id)?),
        },
        amount: assignment.amount,
    })
}

fn handles(values: Vec<u64>) -> Result<Vec<AnalysisHandle>, WireError> {
    check_count(values.len())?;
    values.into_iter().map(handle).collect()
}

fn handle(value: u64) -> Result<AnalysisHandle, WireError> {
    if value == 0 {
        Err(error(WireErrorKind::InvalidId))
    } else {
        Ok(AnalysisHandle(value))
    }
}

fn effect_handle(value: u64) -> Result<vizier_magic::SemanticEffectHandle, WireError> {
    if value == 0 {
        Err(error(WireErrorKind::InvalidId))
    } else {
        Ok(vizier_magic::SemanticEffectHandle(value))
    }
}

fn player(value: u32) -> Result<PlayerId, WireError> {
    if value == 0 {
        Err(error(WireErrorKind::InvalidId))
    } else {
        Ok(PlayerId(value))
    }
}

fn check_count(count: usize) -> Result<(), WireError> {
    if count > vizier_magic::MAX_COMBAT_ANALYSIS_CARDS {
        Err(error(WireErrorKind::CollectionTooLarge))
    } else {
        Ok(())
    }
}

fn error(kind: WireErrorKind) -> WireError {
    WireError::new(kind, "simulation.action")
}

fn decode_proliferate(value: wire::ProliferateAction) -> Result<SimulationActionKind, WireError> {
    check_count(value.players.len())?;
    Ok(SimulationActionKind::ChooseProliferate {
        objects: handles(value.objects)?,
        players: value
            .players
            .into_iter()
            .map(player)
            .collect::<Result<_, _>>()?,
    })
}
