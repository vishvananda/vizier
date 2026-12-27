//! The source becoming the target of any spell or ability (rule 603.2).
use oracle_ir_grammar::model::{
    ir::{self, ObjectFilter as Filter},
    mtg_types::CardType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::trigger::{self, NodeTrigger};
use super::{filter, group_trigger, targets};
use crate::gather::Gather as _;
use crate::{
    TargetSpecPredicate, TriggerControllerScope, TriggerEventKind, TriggerObservationCondition,
    TriggerSubject,
};
use vizier_content_magic::StackCauseKind;

pub(super) fn lower(lowering: &mut Lowering, event: &ir::EventSpec) -> Lowered<NodeTrigger> {
    if !lowering.battlefield_only() {
        return Err(lowering.refuse(
            "EventSpec",
            event,
            NodeCapability::Slot("targeting outside the battlefield"),
        ));
    }
    if first_friendly_target(event) {
        let mut spec = trigger::spec(TriggerEventKind::BecomesTarget, TriggerSubject::Source);
        spec.observation_condition =
            Some(crate::TriggerObservationCondition::FriendlyTargetOrdinal(1));
        spec.controller_scope = crate::TriggerControllerScope::SourceController;
        return Ok(NodeTrigger::single(spec, true));
    }
    let ir::EventSpec::BecomesTarget { objects, kind, by } = event else {
        return Err(lowering.refuse(
            "EventSpec",
            event,
            NodeCapability::Engine("one count of targeting events over this description"),
        ));
    };
    let cause = cause(lowering, event, *kind, by)?;
    let mut trigger = targeted(lowering, objects)?;
    trigger.spec.observation_condition = cause;
    Ok(trigger)
}

/// A player who becomes the target. `objects` describes the spell or ability
/// that chooses the player, and the observer stores only that object.
pub(super) fn players(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    players: &ir::PlayerSet,
    objects: Option<&Filter>,
) -> Lowered<NodeTrigger> {
    let Some(scope) = trigger::scope_of(players) else {
        return Err(lowering.refuse(
            "EventSpec",
            event,
            NodeCapability::Engine("targeting observer for these players"),
        ));
    };
    let cause = match objects {
        Some(objects) => player_cause(lowering, objects)?,
        None => None,
    };
    let mut spec = trigger::spec(
        TriggerEventKind::BecomesTarget,
        TriggerSubject::TargetedPlayer,
    );
    spec.controller_scope = scope;
    spec.observation_condition = cause;
    Ok(NodeTrigger::single(spec, true))
}

/// The cause that a player observer names: who controls the spell or ability,
/// or the description of a spell.
pub(super) fn player_cause(
    lowering: &mut Lowering,
    objects: &Filter,
) -> Lowered<Option<TriggerObservationCondition>> {
    let refused = |lowering: &mut Lowering| {
        lowering.refuse(
            "ObjectFilter",
            objects,
            NodeCapability::Engine("kind or source of the targeting ability"),
        )
    };
    if matches!(objects, Filter::Any) {
        return Ok(None);
    }
    if let Filter::ControlledBy(players) = objects {
        let Some(controller) = trigger::scope_of(players) else {
            return Err(refused(lowering));
        };
        return Ok((controller != TriggerControllerScope::Any).then_some(
            TriggerObservationCondition::StackCause {
                kind: StackCauseKind::Any,
                controller,
                spell: None,
            },
        ));
    }
    let terms = if let Filter::AllOf(terms) = objects {
        terms.as_slice()
    } else {
        std::slice::from_ref(objects)
    };
    if let [abilities, Filter::ControlledBy(players)] = terms
        && any_ability(abilities)
    {
        let Some(controller) = trigger::scope_of(players) else {
            return Err(refused(lowering));
        };
        return Ok(Some(TriggerObservationCondition::StackCause {
            kind: StackCauseKind::Abilities,
            controller,
            spell: None,
        }));
    }
    let spell = |term: &Filter| matches!(term, Filter::OnStack(ir::StackTrait::Spell));
    if !terms.iter().any(spell) {
        return Err(refused(lowering));
    }
    let described: Vec<Filter> = terms
        .iter()
        .filter(|term| !spell(term) && !matches!(term, Filter::Any))
        .cloned()
        .gather();
    let described = match described.len() {
        0 => None,
        1 => described.into_iter().next(),
        _ => Some(Filter::AllOf(described)),
    };
    let described = match described {
        Some(filter) => Some(Box::new(described_spell(lowering, &filter)?)),
        None => None,
    };
    Ok(Some(TriggerObservationCondition::StackCause {
        kind: StackCauseKind::Spells,
        controller: TriggerControllerScope::Any,
        spell: described,
    }))
}

/// An activated or triggered ability on the stack, in either order.
fn any_ability(objects: &Filter) -> bool {
    let Filter::AnyOf(kinds) = objects else {
        return false;
    };
    matches!(
        kinds.as_slice(),
        [
            Filter::OnStack(ir::StackTrait::Activated),
            Filter::OnStack(ir::StackTrait::Triggered)
        ] | [
            Filter::OnStack(ir::StackTrait::Triggered),
            Filter::OnStack(ir::StackTrait::Activated)
        ]
    )
}

/// The permanents that become targets: the source, or each permanent that the
/// filter describes.
fn targeted(lowering: &mut Lowering, objects: &Filter) -> Lowered<NodeTrigger> {
    if matches!(objects, Filter::SameObject(ir::ObjectRef::Source)) {
        return Ok(NodeTrigger::single(
            trigger::spec(TriggerEventKind::BecomesTarget, TriggerSubject::Source),
            true,
        ));
    }
    if other_controlled_creature(objects) {
        let mut spec = trigger::spec(TriggerEventKind::BecomesTarget, TriggerSubject::Any);
        spec.exclude_source = true;
        spec.object_filter = Some(crate::compiler_clause_parts::creature_characteristics(
            Vec::new(),
            crate::TargetSpecControllerRelation::SourceController,
        ));
        return Ok(NodeTrigger::single(spec, false));
    }
    // Every other description is the shared predicate, which the targeting
    // collector tests on each targeted permanent. "A permanent" is every
    // object on the battlefield.
    let objects = if matches!(
        objects,
        Filter::InZone(ir::ZoneScope::Shared(ir::EventZone::Battlefield))
    ) {
        &Filter::Any
    } else {
        objects
    };
    if let Some(trigger) = lowering.trial(|lowering| {
        group_trigger::lower(
            lowering,
            objects,
            TriggerEventKind::BecomesTarget,
            TriggerSubject::Any,
        )
    }) {
        return Ok(trigger);
    }
    Err(lowering.refuse(
        "ObjectFilter",
        objects,
        NodeCapability::Engine("targeting observer for this description of its targets"),
    ))
}

/// An ability alone as the cause: one that a player controls, or one of a
/// permanent that a filter describes.
fn ability_cause(
    lowering: &mut Lowering,
    by: &ir::Operand,
) -> Lowered<Option<TriggerObservationCondition>> {
    if let ir::Operand::Filter(Filter::ControlledBy(players)) = by
        && let Some(controller) = trigger::scope_of(players)
    {
        return Ok(Some(TriggerObservationCondition::StackCause {
            kind: StackCauseKind::Abilities,
            controller,
            spell: None,
        }));
    }
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = by
    else {
        return Ok(None);
    };
    if family != "Abilities" || form != "AbilityOfAPermanent" {
        return Ok(None);
    }
    let [ir::Operand::Objects(sources)] = operands.as_slice() else {
        return Ok(None);
    };
    let ir::ObjectSet::Zone {
        filter,
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
    } = sources
    else {
        return Ok(None);
    };
    let source = described(
        lowering,
        filter,
        vizier_content_magic::TargetObjectDomain::Permanent,
        "targeting observer for this description of the source of the ability",
    )?;
    Ok(Some(TriggerObservationCondition::StackCause {
        kind: StackCauseKind::Abilities,
        controller: TriggerControllerScope::Any,
        spell: Some(Box::new(source)),
    }))
}

/// What has to choose the target: any spell or ability, one that a player
/// controls, a spell that a filter describes, or an ability alone.
fn cause(
    lowering: &mut Lowering,
    event: &ir::EventSpec,
    kind: ir::TargetingKind,
    by: &ir::Operand,
) -> Lowered<Option<TriggerObservationCondition>> {
    if matches!(kind, ir::TargetingKind::Ability)
        && let Some(cause) = ability_cause(lowering, by)?
    {
        return Ok(Some(cause));
    }
    let cause = if let ir::Operand::Term {
        family,
        form,
        operands,
    } = by
        && family == "SpellsAndAbilities"
        && matches!(kind, ir::TargetingKind::SpellOrAbility)
    {
        if form == "AnySpellOrAbility" && operands.is_empty() {
            return Ok(None);
        }
        if form == "ControlledByAPlayer"
            && let [ir::Operand::Players(players)] = operands.as_slice()
            && let Some(controller) = trigger::scope_of(players)
        {
            return Ok((controller != TriggerControllerScope::Any).then_some(
                TriggerObservationCondition::StackCause {
                    kind: StackCauseKind::Any,
                    controller,
                    spell: None,
                },
            ));
        }
        None
    } else if let ir::Operand::Filter(spells) = by
        && matches!(kind, ir::TargetingKind::Spell)
    {
        let spell = if matches!(spells, Filter::Any) {
            None
        } else {
            Some(Box::new(described_spell(lowering, spells)?))
        };
        Some(TriggerObservationCondition::StackCause {
            kind: StackCauseKind::Spells,
            controller: TriggerControllerScope::Any,
            spell,
        })
    } else {
        None
    };
    match cause {
        Some(cause) => Ok(Some(cause)),
        None => Err(lowering.field("by", |lowering| {
            lowering.refuse(
                "EventSpec",
                event,
                NodeCapability::Engine("kind or source of the targeting ability"),
            )
        })),
    }
}

/// The shared predicate, tested on the targeting spell on the stack.
fn described_spell(lowering: &mut Lowering, spells: &Filter) -> Lowered<TargetSpecPredicate> {
    described(
        lowering,
        spells,
        vizier_content_magic::TargetObjectDomain::Spell,
        "targeting observer for this description of the targeting spell",
    )
}

/// The shared predicate of the cause in one domain.
fn described(
    lowering: &mut Lowering,
    objects: &Filter,
    domain: vizier_content_magic::TargetObjectDomain,
    gap: &'static str,
) -> Lowered<TargetSpecPredicate> {
    lowering.field("by", |lowering| {
        let lowered = filter::lower_reading(
            lowering,
            &mut Scope::default(),
            filter::Reads {
                source: true,
                // A permanent can be described by its name (201.2).
                names: domain == vizier_content_magic::TargetObjectDomain::Permanent,
                ..filter::Reads::default()
            },
            objects,
        )?;
        targets::matching(domain, lowered)
            .map(|(_, predicate)| predicate)
            .ok_or_else(|| lowering.refuse("ObjectFilter", objects, NodeCapability::Engine(gap)))
    })
}

pub(super) fn other_controlled_creature(objects: &Filter) -> bool {
    let Filter::AllOf(terms) = objects else {
        return false;
    };
    terms.len() == 3
        && terms.iter().any(|term| matches!(term, Filter::CardType(CardType::Creature)))
        && terms.iter().any(|term| matches!(term,
            Filter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))))
        && terms.iter().any(|term| matches!(term,
            Filter::Not(excluded) if matches!(excluded.as_ref(), Filter::SameObject(ir::ObjectRef::Source))))
}

pub(crate) fn first_friendly_target(event: &ir::EventSpec) -> bool {
    let ir::EventSpec::FirstEachTurn(event) = event else {
        return false;
    };
    let ir::EventSpec::BecomesTarget {
        objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
        kind: ir::TargetingKind::SpellOrAbility,
        by,
    } = event.as_ref()
    else {
        return false;
    };
    matches!(by.as_ref(), ir::Operand::Term { family, form, operands }
        if family == "SpellsAndAbilities" && form == "ControlledByAPlayer"
            && matches!(operands.as_slice(), [ir::Operand::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))]))
}

/// The optional action consumes the object that became a target. It
/// neither targets the creature again nor follows a zone transition.
pub(super) fn optional_airbend(
    trigger: &NodeTrigger,
    body: &ir::Program,
) -> Option<super::NodeBody> {
    if trigger.spec.event != TriggerEventKind::BecomesTarget
        || trigger.spec.subject != TriggerSubject::Any
        || !trigger.spec.exclude_source
        || !trigger.alternatives.is_empty()
    {
        return None;
    }
    let [
        ir::Instruction::Optional {
            decider: ir::PlayerRef::AbilityController,
            body,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::Keyword {
                    actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    action:
                        ir::KeywordAction::Airbend {
                            object: ir::ObjectRef::EventSubject,
                        },
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let code = crate::compiler_airbend::program(crate::AbilityKind::Triggered, &[], true)?;
    let mut node = super::NodeBody::from_program(code);
    node.keyword_actions.insert("Airbend");
    Some(node)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_targeting_accepts_only_the_proved_event() {
        let any = || {
            Box::new(ir::Operand::Term {
                family: "SpellsAndAbilities".to_owned(),
                form: "AnySpellOrAbility".to_owned(),
                operands: Vec::new(),
            })
        };
        let event = |objects, kind, by| ir::EventSpec::BecomesTarget { objects, kind, by };
        let source = || ir::ObjectFilter::SameObject(ir::ObjectRef::Source);
        let accepted = event(source(), ir::TargetingKind::SpellOrAbility, any());
        let lowered = lower(&mut Lowering::default(), &accepted).unwrap();
        assert_eq!(lowered.spec.event, TriggerEventKind::BecomesTarget);
        assert_eq!(lowered.spec.subject, TriggerSubject::Source);
        assert_eq!(
            lowered.spec.controller_scope,
            crate::TriggerControllerScope::Any
        );
        let mut battlefield = Lowering::default();
        let _ = battlefield
            .zones
            .replace(vec![crate::AbilityZone::Battlefield]);
        assert!(lower(&mut battlefield, &accepted).is_ok());
        let mut hand = Lowering::default();
        let _ = hand.zones.replace(vec![crate::AbilityZone::Hand]);
        assert!(lower(&mut hand, &accepted).is_err());
        let spell = event(
            source(),
            ir::TargetingKind::Spell,
            Box::new(ir::Operand::Filter(ir::ObjectFilter::Any)),
        );
        assert_eq!(
            lower(&mut Lowering::default(), &spell)
                .unwrap()
                .spec
                .observation_condition,
            Some(TriggerObservationCondition::StackCause {
                kind: StackCauseKind::Spells,
                controller: TriggerControllerScope::Any,
                spell: None,
            })
        );
        // Any permanent can be the target that the trigger observes.
        let every = event(
            ir::ObjectFilter::Any,
            ir::TargetingKind::SpellOrAbility,
            any(),
        );
        let lowered = lower(&mut Lowering::default(), &every).unwrap();
        assert_eq!(lowered.spec.event, TriggerEventKind::BecomesTarget);
        assert_ne!(lowered.spec.subject, TriggerSubject::Source);
        for refusal in [
            event(source(), ir::TargetingKind::Spell, any()),
            event(source(), ir::TargetingKind::Ability, any()),
            event(
                source(),
                ir::TargetingKind::SpellOrAbility,
                Box::new(ir::Operand::Term {
                    family: "SpellsAndAbilities".to_owned(),
                    form: "AnySpellOrAbility".to_owned(),
                    operands: vec![ir::Operand::Players(ir::PlayerSet::All)],
                }),
            ),
        ] {
            assert!(
                lower(&mut Lowering::default(), &refusal).is_err(),
                "{refusal:?}"
            );
        }
    }

    #[test]
    fn source_targeting_composes_with_a_controller_effect() {
        let audits = super::super::tests::audit(
            "Creature",
            "Whenever this creature becomes the target of a spell or ability, you gain 1 life.",
        );
        assert!(
            audits.iter().all(super::super::AbilityAudit::admitted),
            "{audits:?}"
        );
    }
}
