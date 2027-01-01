//! Scripted native intent becomes a recipient action in the issuing namespace.
//! Compliance aliases are host input, never permission to expose private IDs.
#![forbid(clippy::wildcard_enum_match_arm)]
#[path = "scripted_optional_payment.rs"]
mod optional_payment;
use super::simulation_actions::{Context, context_command};
use crate::{
    CombatDamageTarget, MagicCommand, ManaPaymentChoice, SemanticTargetGroup, SimulationAction,
    SimulationActionKind as Kind, SimulationDamage, SimulationError, SimulationManaActivation,
    SimulationPaymentSelection, SimulationTarget, Target, VisibleActionKind,
};
use vizier_core::PlayerId;

/// Whether `named` divides mana among colors and `offered` is one of them.
fn divides_into(named: crate::state::ManaPick, offered: crate::state::ManaPick) -> bool {
    match (named, offered) {
        (crate::state::ManaPick::Combination(named), crate::state::ManaPick::Kind(offered)) => {
            named.parts().any(|(kind, _)| kind == offered)
        }
        (
            crate::state::ManaPick::Combination(_)
            | crate::state::ManaPick::Kind(_)
            | crate::state::ManaPick::Replacement { .. },
            crate::state::ManaPick::Combination(_) | crate::state::ManaPick::Replacement { .. },
        )
        | (
            crate::state::ManaPick::Kind(_) | crate::state::ManaPick::Replacement { .. },
            crate::state::ManaPick::Kind(_),
        ) => false,
    }
}

#[path = "scripted_action_finish.rs"]
mod finish;

pub(super) fn bind(
    context: &Context,
    player: PlayerId,
    command: &MagicCommand,
) -> Result<SimulationAction, SimulationError> {
    if context.view.viewer != player {
        return Err(SimulationError::InvalidAction);
    }
    let object = |id| context.bound_object(id);
    let target = |target| match target {
        Target::Object(id) => object(id).map(SimulationTarget::Card),
        Target::Player(id) => Ok(SimulationTarget::Player(id)),
    };
    let kind = match command {
        MagicCommand::ChooseStartingPlayer { on_play } => {
            Kind::ChooseStartingPlayer { on_play: *on_play }
        }
        MagicCommand::KeepOpeningHand => Kind::Keep,
        MagicCommand::Mulligan => Kind::Mulligan,
        MagicCommand::PlayLand { object: id } => Kind::PlayLand(object(*id)?),
        MagicCommand::CastSpell { object: id } => {
            Kind::Cast(offered_source(context, *id, VisibleActionKind::CastSpell)?)
        }
        MagicCommand::PlayBackFace { object: id } => Kind::PlayBackFace(offered_source(
            context,
            *id,
            VisibleActionKind::PlayBackFace,
        )?),
        MagicCommand::PassPriority => Kind::Pass,
        MagicCommand::ActivateAbility { activation } => Kind::ActivateAbility {
            source: offered_source(
                context,
                activation.source,
                VisibleActionKind::ActivateAbility,
            )?,
            ordinal: activation.ability_ordinal,
        },
        MagicCommand::ActivateManaAbility { activation } => Kind::ActivateMana {
            source: object(activation.source)?,
            ordinal: activation.ability_ordinal,
            mana: activation.mana_kind,
            accepted: None,
        },
        MagicCommand::ActivateManaAbilityWithTriggeredMana {
            activation,
            accepted,
        } => Kind::ActivateMana {
            source: object(activation.source)?,
            ordinal: activation.ability_ordinal,
            mana: activation.mana_kind,
            accepted: Some(
                accepted
                    .iter()
                    .map(|choice| {
                        Ok(super::SemanticTriggeredManaSelection {
                            source: object(choice.source)?,
                            ability: choice.ability,
                            amount: choice.amount,
                            produced_kind: None,
                        })
                    })
                    .collect::<Result<_, SimulationError>>()?,
            ),
        },
        MagicCommand::ChooseManaAbility { activation, .. } => Kind::ChooseManaAbility {
            source: object(activation.source)?,
            ordinal: activation.ability_ordinal,
            mana: activation.mana_kind,
        },
        MagicCommand::ChooseVariables { variables, .. } => {
            Kind::ChooseVariables(variables.iter().map(|v| (v.variable, v.value)).collect())
        }
        MagicCommand::ChooseModes { modes, .. } => Kind::ChooseModes(modes.clone()),
        MagicCommand::ChooseTargets { groups, .. } => {
            Kind::ChooseTargets(bound_groups(groups, target)?)
        }
        MagicCommand::ChooseProliferate {
            objects, players, ..
        } => Kind::ChooseProliferate {
            objects: objects
                .iter()
                .map(|id| object(*id))
                .collect::<Result<_, _>>()?,
            players: players.clone(),
        },
        MagicCommand::ChooseObject { object: id, .. } => Kind::ChooseObject(object(*id)?),
        MagicCommand::ChooseObjectGroup { objects, .. } => Kind::SelectCards(
            objects
                .iter()
                .map(|id| object(*id))
                .collect::<Result<_, _>>()?,
        ),
        MagicCommand::ChooseDiscardPlacement { library_top, .. } => Kind::ChooseDiscardPlacement(
            library_top
                .iter()
                .map(|id| object(*id))
                .collect::<Result<_, _>>()?,
        ),
        MagicCommand::ChooseBasicLandType { land_type, .. } => {
            Kind::ChooseBasicLandType(*land_type)
        }
        MagicCommand::ChooseDamageInterception { option, .. } => {
            Kind::ChooseDamageInterception(*option)
        }
        MagicCommand::ChooseReplacement { option, .. } => Kind::ChooseReplacement(*option),
        MagicCommand::ChooseTriggerOrder { order, .. } => Kind::OrderTriggers(order.clone()),
        MagicCommand::ChoosePayment {
            choice: ManaPaymentChoice::Pay(selection),
            ..
        } => Kind::Pay(payment_selection(context, selection, None)?),
        MagicCommand::ChoosePayment {
            choice: ManaPaymentChoice::Contribute { amount, payment },
            ..
        } => Kind::Pay(payment_selection(context, payment, Some(*amount))?),
        MagicCommand::ChoosePayment {
            choice:
                ManaPaymentChoice::Splice {
                    source,
                    ability_ordinal,
                },
            ..
        } => Kind::Splice {
            source: object(*source).map_err(|_| SimulationError::InvalidAction)?,
            ordinal: *ability_ordinal,
        },
        MagicCommand::ChoosePayment {
            choice: ManaPaymentChoice::Teamwork,
            ..
        } => Kind::Teamwork,
        MagicCommand::ChoosePayment {
            choice: ManaPaymentChoice::Bargain,
            ..
        } => Kind::Bargain,
        MagicCommand::ChoosePayment {
            choice: ManaPaymentChoice::Kick,
            ..
        } => Kind::Kick,
        MagicCommand::ChoosePayment {
            choice: ManaPaymentChoice::KickSecond,
            ..
        } => Kind::KickSecond,
        MagicCommand::ChoosePayment {
            choice: ManaPaymentChoice::Replicate { ability },
            ..
        } => Kind::Replicate(*ability),
        MagicCommand::ChoosePayment {
            choice: choice @ ManaPaymentChoice::Buyback,
            ..
        } => optional_payment::election(choice)?,
        MagicCommand::ChoosePayment {
            choice: ManaPaymentChoice::Assist { player },
            ..
        } => Kind::Pay(SimulationPaymentSelection {
            assist_player: Some(*player),
            ..Default::default()
        }),
        MagicCommand::ChoosePayment {
            choice: ManaPaymentChoice::Cancel,
            ..
        } => Kind::CancelPayment,
        MagicCommand::ChoosePayment {
            choice: ManaPaymentChoice::PayLife,
            ..
        } => Kind::PayAlternativeLife,
        MagicCommand::DeclareAttackers {
            attacker_defenders,
            attackers,
            defender,
            bands,
        } if bands.is_empty() => Kind::Attack {
            attacker_defenders: super::attack_defenders::export(context, attacker_defenders)?,
            attackers: attackers
                .iter()
                .map(|id| object(*id))
                .collect::<Result<_, _>>()?,
            defender: *defender,
        },
        MagicCommand::DeclareBlockers { blocks } => Kind::Block(
            blocks
                .iter()
                .map(|b| Ok((object(b.blocker)?, object(b.attacker)?)))
                .collect::<Result<_, SimulationError>>()?,
        ),
        MagicCommand::AssignCombatDamage { assignments } => Kind::Damage(
            assignments
                .iter()
                .map(|a| {
                    Ok(SimulationDamage {
                        source: object(a.source)?,
                        amount: a.amount,
                        target: target(match a.recipient {
                            CombatDamageTarget::Object(id) => Target::Object(id),
                            CombatDamageTarget::Player(id) => Target::Player(id),
                        })?,
                    })
                })
                .collect::<Result<_, SimulationError>>()?,
        ),
        // Explicit choices validate through their current typed domains.
        // Bot enumeration limits do not determine human action availability.
        MagicCommand::ChooseValue { .. }
        | MagicCommand::ChooseTappedState { .. }
        | MagicCommand::ChooseTextWordSubstitution { .. }
        | MagicCommand::ChooseComponent { .. }
        | MagicCommand::DecisionCancellation { .. }
        | MagicCommand::TakeSpecialAction { .. } => super::scripted_prompt::kind(context, command)?,
        MagicCommand::ChooseVenture { option, .. } => Kind::ChooseVenture(*option),
        MagicCommand::Concede
        | MagicCommand::DeclareAttackers { .. }
        | MagicCommand::ChoosePayment {
            choice: ManaPaymentChoice::AutoPay { .. },
            ..
        } => return Err(SimulationError::UnsupportedProfile),
    };
    finish::bind(context, player, command, kind)
}

/// A private fixture alias cannot authorize a source that was never offered.
fn offered_source(
    context: &Context,
    object: vizier_core::ObjectId,
    kind: VisibleActionKind,
) -> Result<crate::AnalysisHandle, SimulationError> {
    context
        .view
        .actions
        .iter()
        .filter(|offer| offer.kind == kind)
        .filter_map(|offer| offer.source.map(crate::AnalysisHandle))
        .find(|handle| context.object(*handle) == Ok(object))
        .ok_or(SimulationError::InvalidAction)
}

fn validate_offer(context: &Context, kind: &Kind) -> Result<(), SimulationError> {
    use VisibleActionKind as Offer;
    if let Kind::Damage(assignments) = kind {
        return assignments
            .iter()
            .all(|damage| {
                context.view.actions.iter().any(|offer| {
                    offer.kind == Offer::AssignCombatDamage && offer.source == Some(damage.source.0)
                })
            })
            .then_some(())
            .ok_or(SimulationError::InvalidAction);
    }
    let expected = match kind {
        Kind::ChooseStartingPlayer { on_play: true } => Offer::PlayFirst,
        Kind::ChooseStartingPlayer { on_play: false } => Offer::DrawFirst,
        Kind::Keep => Offer::KeepOpeningHand,
        Kind::Mulligan => Offer::Mulligan,
        Kind::PlayLand(_) => Offer::PlayLand,
        Kind::Cast(_) => Offer::CastSpell,
        Kind::PlayBackFace(_) => Offer::PlayBackFace,
        Kind::Pass => Offer::PassPriority,
        Kind::ActivateAbility { .. } => Offer::ActivateAbility,
        Kind::ActivateMana { .. } => Offer::ActivateManaAbility,
        Kind::ActivateSpecialMana(_) => Offer::TakeSpecialAction,
        Kind::Attack { .. } => Offer::DeclareAttackers,
        Kind::Block(_) => Offer::DeclareBlockers,
        Kind::Damage(_) => Offer::AssignCombatDamage,
        Kind::SelectCards(_)
        | Kind::ChooseDiscardPlacement(_)
        | Kind::PaySource { .. }
        | Kind::PaySpecial(_)
        | Kind::CommitPayment
        | Kind::SpendFloating(_)
        | Kind::CancelPayment
        | Kind::PayAlternativeLife
        | Kind::Teamwork
        | Kind::Bargain
        | Kind::Kick
        | Kind::KickSecond
        | Kind::Replicate(_)
        | Kind::Buyback
        | Kind::Splice { .. }
        | Kind::Pay(_)
        | Kind::ChooseTarget(_)
        | Kind::ChooseTargets(_)
        | Kind::CancelTarget
        | Kind::ChooseVariables(_)
        | Kind::ChooseModes(_)
        | Kind::ChooseObject(_)
        | Kind::ChooseProliferate { .. }
        | Kind::ChooseComponent(_)
        | Kind::ChooseManaAbility { .. }
        | Kind::SacrificeForPayment(_)
        | Kind::RemoveCounterForPayment(_)
        | Kind::ChooseTappedState { .. }
        | Kind::ChooseVenture(_)
        | Kind::ChooseBasicLandType(_)
        | Kind::ChooseBoolean(_)
        | Kind::ChooseScalar(_)
        | Kind::ChooseTextWord { .. }
        | Kind::ChooseDamageInterception(_)
        | Kind::ChooseReplacement(_)
        | Kind::OrderTriggers(_)
        | Kind::CancelChoice => return Ok(()),
    };
    context
        .view
        .actions
        .iter()
        .any(|offer| {
            if offer.kind != expected {
                return false;
            }
            match kind {
                Kind::PlayLand(handle) | Kind::Cast(handle) | Kind::PlayBackFace(handle) => {
                    offer.source == Some(handle.0)
                }
                Kind::ActivateAbility { source, ordinal } => {
                    offer.source == Some(source.0) && offer.ability_ordinal == Some(*ordinal)
                }
                Kind::ActivateMana {
                    source,
                    ordinal,
                    mana,
                    accepted,
                } => {
                    offer.source == Some(source.0)
                        && offer.ability_ordinal == Some(*ordinal)
                        && offer.mana_kind.map_or(mana.is_none(), |fixed| {
                            Some(fixed) == *mana
                                // A division that is not listed binds to the
                                // offer of one of its colors. The engine
                                // checks the amount as it takes the command.
                                || mana.is_some_and(|pick| divides_into(pick, fixed))
                        })
                        && accepted.as_deref().is_none_or(|chosen| {
                            super::simulation_triggered_mana::offers(context, offer, chosen)
                        })
                }
                Kind::ActivateSpecialMana(handle) => offer
                    .effect
                    .is_some_and(|effect| context.bound_effect(effect) == Ok(*handle)),
                Kind::Attack {
                    attackers,
                    defender,
                    attacker_defenders,
                } => {
                    offer.player_candidates.contains(defender)
                        && attacker_defenders.iter().all(|(attacker, target)| {
                            offer.preview.as_ref().is_some_and(|preview| {
                                preview.attacks.iter().any(|row| {
                                    row.attacker == attacker.0
                                        && row.defender_choices.iter().any(|choice| {
                                            match (choice, target) {
                                                (
                                                    crate::VisibleDefender::Player(a),
                                                    SimulationTarget::Player(b),
                                                ) => a == b,
                                                (
                                                    crate::VisibleDefender::Planeswalker(a)
                                                    | crate::VisibleDefender::Battle(a),
                                                    SimulationTarget::Card(b),
                                                ) => *a == b.0,
                                                (
                                                    crate::VisibleDefender::Player(_),
                                                    SimulationTarget::Card(_),
                                                )
                                                | (
                                                    crate::VisibleDefender::Planeswalker(_)
                                                    | crate::VisibleDefender::Battle(_),
                                                    SimulationTarget::Player(_),
                                                ) => false,
                                            }
                                        })
                                })
                            })
                        })
                        && attackers
                            .iter()
                            .all(|handle| offer.object_candidates.contains(&handle.0))
                        && offer.preview.as_ref().is_none_or(|preview| {
                            super::simulation_attack_defenders::within_limits(
                                context,
                                preview,
                                attackers,
                                *defender,
                                attacker_defenders,
                            )
                        })
                }
                Kind::Block(blocks) => {
                    blocks
                        .iter()
                        .all(|(blocker, _)| offer.object_candidates.contains(&blocker.0))
                        && offer.preview.as_ref().is_none_or(|preview| {
                            preview.limits.admits_blockers(
                                blocks
                                    .iter()
                                    .map(|(blocker, _)| blocker.0)
                                    .collect::<std::collections::BTreeSet<_>>()
                                    .len(),
                            )
                        })
                }
                Kind::Damage(_) => unreachable!("damage assignment offered above"),
                Kind::ChooseStartingPlayer { .. }
                | Kind::Keep
                | Kind::Mulligan
                | Kind::Pass
                | Kind::SelectCards(_)
                | Kind::ChooseDiscardPlacement(_)
                | Kind::PaySource { .. }
                | Kind::PaySpecial(_)
                | Kind::CommitPayment
                | Kind::SpendFloating(_)
                | Kind::CancelPayment
                | Kind::PayAlternativeLife
                | Kind::Teamwork
                | Kind::Bargain
                | Kind::Kick
                | Kind::KickSecond
                | Kind::Replicate(_)
                | Kind::Buyback
                | Kind::Splice { .. }
                | Kind::Pay(_)
                | Kind::ChooseTarget(_)
                | Kind::ChooseTargets(_)
                | Kind::CancelTarget
                | Kind::ChooseVariables(_)
                | Kind::ChooseModes(_)
                | Kind::ChooseObject(_)
                | Kind::ChooseProliferate { .. }
                | Kind::ChooseComponent(_)
                | Kind::ChooseManaAbility { .. }
                | Kind::SacrificeForPayment(_)
                | Kind::RemoveCounterForPayment(_)
                | Kind::ChooseTappedState { .. }
                | Kind::ChooseVenture(_)
                | Kind::ChooseBasicLandType(_)
                | Kind::ChooseBoolean(_)
                | Kind::ChooseScalar(_)
                | Kind::ChooseTextWord { .. }
                | Kind::ChooseDamageInterception(_)
                | Kind::ChooseReplacement(_)
                | Kind::OrderTriggers(_)
                | Kind::CancelChoice => true,
            }
        })
        .then_some(())
        .ok_or(SimulationError::InvalidAction)
}

#[cfg(test)]
#[path = "scripted_action_tests.rs"]
mod tests;

fn bound_groups(
    groups: &[crate::TargetSelection],
    target: impl Fn(Target) -> Result<SimulationTarget, SimulationError>,
) -> Result<Vec<SemanticTargetGroup>, SimulationError> {
    groups
        .iter()
        .map(|g| {
            Ok(SemanticTargetGroup {
                group_id: g.group_id,
                divisions: g.divisions.clone(),
                targets: g
                    .targets
                    .iter()
                    .copied()
                    .map(&target)
                    .collect::<Result<_, _>>()?,
            })
        })
        .collect()
}

fn payment_selection(
    context: &Context,
    selection: &crate::PaymentSelection,
    amount: Option<i64>,
) -> Result<SimulationPaymentSelection, SimulationError> {
    Ok(SimulationPaymentSelection {
        assist_player: None,
        assist_amount: amount,
        phyrexian_life: selection.phyrexian_life,
        triggered_mana: super::simulation_triggered_mana::project_payment(
            &selection.triggered_mana,
            |object| context.bound_object(object),
        )?,
        sources: selection
            .sources
            .iter()
            .map(|s| {
                Ok(SimulationManaActivation {
                    source: context.bound_object(s.source)?,
                    ordinal: s.ability_ordinal,
                    mana: s.mana_kind,
                    sacrifice: s
                        .sacrifice
                        .map(|object| context.bound_object(object))
                        .transpose()?,
                    counters_removed: s.counters_removed,
                })
            })
            .collect::<Result<_, SimulationError>>()?,
        special_sources: selection
            .special_sources
            .iter()
            .map(|id| context.bound_effect(*id))
            .collect::<Result<_, _>>()?,
        floating: selection.floating.clone(),
        floating_assignments: selection.floating_assignments.clone(),
        sacrifices: selection
            .sacrifices
            .iter()
            .map(|id| context.bound_object(*id))
            .collect::<Result<_, _>>()?,
        counters: selection
            .counters
            .iter()
            .map(|pick| {
                Ok(super::SemanticCounterOffer {
                    object: context.bound_object(pick.object)?,
                    kind: pick.kind,
                })
            })
            .collect::<Result<_, SimulationError>>()?,
    })
}
