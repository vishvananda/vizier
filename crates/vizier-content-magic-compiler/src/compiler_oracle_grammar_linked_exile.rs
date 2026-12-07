//! Targeted exile tied to a source duration or a separate linked return trigger.

use oracle_ir_grammar::model::ir;

use crate::{
    ActivationSpec, LinkedExileProcedureKind, ResolutionPaymentOutcome, TargetSpecPredicate,
    compiler_triggers,
};

use super::{
    Lowered, activation, first_target, is_source_entry, payment, permanents, single_operation,
    single_target, target_domain, unannounced, unrestricted_activation,
};

#[path = "compiler_oracle_grammar_exile_selected_until_end_step.rs"]
mod selected_until_end_step;

#[path = "compiler_oracle_grammar_exile_aura_group.rs"]
mod aura_group;
pub(super) use aura_group::activated as attached_group;

pub(super) fn selected_until_end_step(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    selected_until_end_step::classify_parts(event, announcement, body)?;
    let mut ast = compiler_triggers::source_enters_exiles_target_ast(
        TargetSpecPredicate::Player,
        LinkedExileProcedureKind::WhileSourceRemains,
    );
    let crate::AbilityAst::TriggeredEffects {
        targets, effects, ..
    } = &mut ast
    else {
        return None;
    };
    targets.clear();
    *effects = vec![crate::compiler_schedule::plan::selected_exile::effect()];
    Some((
        ast,
        "trigger.source_enters_choose_exile_until_end_step",
        "zone.choose_exile_until_end_step",
    ))
}

pub(super) fn temporary(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    if !is_source_entry(event) {
        return None;
    }
    let [
        ir::Instruction::Effect { result, operation },
        ir::Instruction::Effect {
            operation:
                ir::Operation::ReturnAfter {
                    objects:
                        ir::ObjectSet::Transition {
                            result: moved,
                            phase: ir::ObjectPhase::After,
                        },
                    duration: ir::Duration::WhileOnBattlefield(ir::ObjectRef::Source),
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if result.0 != moved.0 {
        return None;
    }
    Some((
        compiler_triggers::source_enters_exiles_target_ast(
            exile_target(announcement, operation)?,
            LinkedExileProcedureKind::WhileSourceRemains,
        ),
        "trigger.source_enters_temporary_exile",
        "zone.exile_target_until_source_leaves",
    ))
}

pub(in crate::compiler) struct LinkedPair {
    acquisition: usize,
    release: usize,
    target: TargetSpecPredicate,
    kind: Acquisition,
}

enum Acquisition {
    Entry,
    Activated(Box<ActivationSpec>),
}

enum Release {
    Leave,
    UpkeepSacrifice,
}

impl LinkedPair {
    pub(in crate::compiler) fn lower(&self, ordinal: usize) -> Option<Lowered> {
        if ordinal == self.acquisition {
            Some(match &self.kind {
                Acquisition::Entry => (
                    compiler_triggers::source_enters_exiles_target_ast(
                        self.target.clone(),
                        LinkedExileProcedureKind::ExileLinkedTarget,
                    ),
                    "trigger.source_enters_linked_target_exile",
                    "trigger.source_enters_linked_target_exile",
                ),
                Acquisition::Activated(activation) => crate::compiler_linked_exile::retain_target(
                    activation.as_ref().clone(),
                    self.target.clone(),
                ),
            })
        } else if ordinal == self.release {
            Some(match &self.kind {
                Acquisition::Entry => (
                    compiler_triggers::return_linked_target(),
                    "trigger.source_leaves_return_linked_target",
                    "trigger.source_leaves_return_linked_target",
                ),
                Acquisition::Activated(_) => {
                    compiler_triggers::return_exiled_after_sacrificing_source()
                }
            })
        } else {
            None
        }
    }
}

pub(in crate::compiler) fn pair(abilities: &[ir::Ability]) -> Option<LinkedPair> {
    let mut acquisition = None;
    let mut release = None;
    for (ordinal, ability) in abilities.iter().enumerate() {
        let mut ability = ability;
        while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
            ability = inner;
        }
        if let Some((target, kind)) = acquire(ability) {
            if acquisition.replace((ordinal, target, kind)).is_some() {
                return None;
            }
        } else if let Some(kind) = release_kind(ability)
            && release.replace((ordinal, kind)).is_some()
        {
            return None;
        }
    }
    let (acquisition, target, kind) = acquisition?;
    let (release, destination) = release?;
    matches!(
        (&kind, destination),
        (Acquisition::Entry, Release::Leave)
            | (Acquisition::Activated(_), Release::UpkeepSacrifice)
    )
    .then_some(LinkedPair {
        acquisition,
        release,
        target,
        kind,
    })
}

fn acquire(ability: &ir::Ability) -> Option<(TargetSpecPredicate, Acquisition)> {
    match ability {
        ir::Ability::Triggered {
            event,
            intervening_if: None,
            limits:
                ir::TriggerLimits {
                    per_turn: None,
                    total: None,
                },
            announcement,
            body,
        } if is_source_entry(event) => Some((
            exile_target(announcement, single_operation(body)?)?,
            Acquisition::Entry,
        )),
        ir::Ability::Activated {
            origin: ir::ActivationOrigin::Ordinary,
            cost,
            limits,
            announcement,
            body,
        } if unrestricted_activation(limits)
            && matches!(
                cost.parts.as_slice(),
                [ir::CostPart::TapSymbol] | [ir::CostPart::Mana(_), ir::CostPart::TapSymbol]
            ) =>
        {
            Some((
                exile_target(announcement, single_operation(body)?)?,
                Acquisition::Activated(Box::new(activation::fixed_activation(cost, limits)?)),
            ))
        }
        _ => None,
    }
}

fn release_kind(ability: &ir::Ability) -> Option<Release> {
    let ir::Ability::Triggered {
        event,
        intervening_if: None,
        limits: ir::TriggerLimits {
            per_turn: None,
            total: None,
        },
        announcement,
        body,
    } = ability
    else {
        return None;
    };
    if !unannounced(announcement) {
        return None;
    }
    match event {
        ir::EventSpec::Object {
            event: ir::ObjectEvent::LeavesBattlefield,
            objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
        } if returns_linked_card(single_operation(body)?) => Some(Release::Leave),
        ir::EventSpec::Turn {
            point: ir::TurnPoint::UpkeepBegins,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        } => {
            let (ir::PlayerRef::AbilityController, cost, ResolutionPaymentOutcome::Paid, branch) =
                payment::optional_payment(&body.instructions)?
            else {
                return None;
            };
            if !matches!(
                cost.parts.as_slice(),
                [ir::CostPart::Sacrifice {
                    objects: ir::ObjectSet::One(ir::ObjectRef::Source),
                    choose: None,
                }]
            ) {
                return None;
            }
            linked_cards_in_exile(return_to_owner(single_operation(branch)?)?)
                .then_some(Release::UpkeepSacrifice)
        }
        _ => None,
    }
}

fn exile_target(
    announcement: &ir::Announcement,
    operation: &ir::Operation,
) -> Option<TargetSpecPredicate> {
    let target = single_target(announcement)?;
    let ir::Operation::Move {
        objects,
        destination:
            ir::MovementDestination::Exile {
                visibility: ir::ExileVisibility::FaceUp,
                arrival,
            },
        qualifiers,
    } = operation
    else {
        return None;
    };
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) || !first_target(objects)
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
        || !qualifiers.is_empty()
    {
        return None;
    }
    compiler_triggers::source_exile_target_predicate(permanents::permanent_selector(
        &target.filter,
    )?)
}

fn returns_linked_card(operation: &ir::Operation) -> bool {
    return_to_owner(operation).is_some_and(linked_cards_in_exile)
}

fn return_to_owner(operation: &ir::Operation) -> Option<&ir::ObjectSet> {
    let ir::Operation::Move {
        objects,
        destination:
            ir::MovementDestination::Battlefield {
                controller: ir::EntryController::Owner,
                arrival,
            },
        qualifiers,
    } = operation
    else {
        return None;
    };
    (qualifiers.is_empty()
        && arrival.controller.is_none()
        && !arrival.tapped
        && arrival.counters.is_empty()
        && arrival.states.is_empty())
    .then_some(objects)
}

pub(in crate::compiler) fn hideaway_return(
    ability: &ir::Ability,
    preceding: &[ir::Ability],
) -> Option<super::Lowered> {
    let ir::Ability::Triggered {
        event:
            ir::EventSpec::Object {
                event: ir::ObjectEvent::LeavesBattlefield,
                objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
            },
        intervening_if: None,
        limits: ir::TriggerLimits {
            per_turn: None,
            total: None,
        },
        announcement,
        body,
    } = super::without_presentation(ability)
    else {
        return None;
    };
    let ir::Operation::Move {
        objects,
        destination: ir::MovementDestination::OwnersHand(arrival),
        qualifiers,
    } = super::single_operation(body)?
    else {
        return None;
    };
    if !super::unannounced(announcement)
        || !linked_cards_in_exile(objects)
        || !qualifiers.is_empty()
        || !arrival.counters.is_empty()
        || !arrival.states.is_empty()
        || preceding
            .iter()
            .filter(|ability| {
                matches!(
                    super::without_presentation(ability),
                    ir::Ability::Mechanic {
                        mechanic: ir::Mechanic::Hideaway,
                        ..
                    }
                )
            })
            .count()
            != 1
    {
        return None;
    }
    crate::compiler_hideaway::return_to_hand()
}

fn linked_cards_in_exile(objects: &ir::ObjectSet) -> bool {
    matches!(
        objects,
        ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Exile),
            kind: ir::ObjectKind::Card,
            filter: ir::ObjectFilter::ExiledWith(ir::ObjectRef::Source),
        }
    )
}
