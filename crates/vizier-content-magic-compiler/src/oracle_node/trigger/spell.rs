//! The spells a cast trigger names, and the zone they were cast from.

use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::CardType;
use vizier_rules::{ObjectPredicate, ObjectStateFact};

use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::trigger::NodeTrigger;
use crate::oracle_node::{filter, targets, vocabulary};
use crate::{PermanentType, TargetSpecPredicate, TriggerEventKind, TriggerObservationCondition};

/// "A spell that targets one or more creatures" is one cast of a spell with
/// such a target, the same quality that "a spell that targets a creature"
/// names (rules 601.2c and 603.2c).
pub(super) fn spell_that_targets(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    spells: &ir::ObjectFilter,
    targets: &ir::ObjectSet,
) -> Lowered<NodeTrigger> {
    if let (ir::ObjectFilter::Any, Some(types)) = (spells, targeted_permanents(targets)) {
        let mut trigger = super::event_part(
            lowering,
            &ir::EventSpec::Spell {
                event: ir::SpellEvent::Cast,
                players: players.clone(),
                spells: ir::ObjectFilter::Any,
            },
        )?;
        if trigger.spec.observation_condition.is_none() {
            trigger.spec.observation_condition = Some(
                TriggerObservationCondition::SpellTargetsPermanentTypes(types),
            );
            return Ok(trigger);
        }
    }
    let targeting =
        ir::ObjectFilter::TargetsAny(Box::new(ir::Recipients::Objects(targets.clone())));
    let spells = if matches!(spells, ir::ObjectFilter::Any) {
        targeting
    } else {
        ir::ObjectFilter::AllOf([spells.clone(), targeting].into_iter().collect())
    };
    super::event_part(
        lowering,
        &ir::EventSpec::Spell {
            event: ir::SpellEvent::Cast,
            players: players.clone(),
            spells,
        },
    )
}

/// The types of "one or more permanents" or "one or more creatures" on the
/// battlefield, with no other quality. No type names every permanent.
fn targeted_permanents(targets: &ir::ObjectSet) -> Option<Vec<PermanentType>> {
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter,
    } = targets
    else {
        return None;
    };
    if matches!(filter, ir::ObjectFilter::Any) {
        return Some(Vec::new());
    }
    let ir::ObjectFilter::CardType(card_type) = filter else {
        return None;
    };
    vocabulary::permanent_type(card_type).map(|kind| vec![kind])
}

/// Lower a cast's spell quality or its supported numeric property test.
pub(super) fn spell_observation(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
) -> Lowered<(TargetSpecPredicate, Option<TriggerObservationCondition>)> {
    spell_observation_for_cast(lowering, filter, false)
}

pub(super) fn controller_cast_observation(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
) -> Lowered<(TargetSpecPredicate, Option<TriggerObservationCondition>)> {
    spell_observation_for_cast(lowering, filter, true)
}

fn spell_observation_for_cast(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
    controller_cast: bool,
) -> Lowered<(TargetSpecPredicate, Option<TriggerObservationCondition>)> {
    // The stack predicate tests the spell's types. The separate observation
    // tests a relation to cards in the caster's zone at that same instant.
    if lowering.battlefield_only()
        && let Some(predicate) = spell_types_beside_name(filter)
    {
        return Ok((
            predicate,
            Some(TriggerObservationCondition::SpellNameInCasterGraveyard),
        ));
    }
    if let Some(observation) = crate::oracle_node::filter::cast_property(filter) {
        return Ok((TargetSpecPredicate::Spell, Some(observation)));
    }
    Ok((
        spell_filter_for_cast(lowering, filter, controller_cast)?,
        None,
    ))
}

fn spell_types_beside_name(filter: &ir::ObjectFilter) -> Option<TargetSpecPredicate> {
    use ir::ObjectFilter as F;
    if filter::shares_name_in_caster_graveyard(filter) {
        return Some(TargetSpecPredicate::Spell);
    }
    let F::AllOf(terms) = filter else {
        return None;
    };
    let [first, second] = terms.as_slice() else {
        return None;
    };
    let types = if filter::shares_name_in_caster_graveyard(first) {
        second
    } else if filter::shares_name_in_caster_graveyard(second) {
        first
    } else {
        return None;
    };
    let alternatives = if let F::AnyOf(parts) = types {
        parts.as_slice()
    } else {
        std::slice::from_ref(types)
    };
    spell_alternatives(alternatives)
        .filter(|predicate| matches!(predicate, TargetSpecPredicate::SpellCardTypes(_)))
}

/// A spell's origin is the zone it was cast from. The hand exclusion
/// belongs to that spell's caster, including when counting earlier casts.
pub(crate) fn outside_controller_hand(event: &ir::EventSpec) -> bool {
    use ir::{EventSpec, EventZone, ObjectFilter, ObjectRef, PlayerRef, PlayerSet, SpellEvent};
    let EventSpec::Spell {
        event: SpellEvent::Cast,
        players: PlayerSet::One(PlayerRef::AbilityController),
        spells: ObjectFilter::Not(filter),
    } = event
    else {
        return false;
    };
    matches!(filter.as_ref(), ObjectFilter::Cast {
        by: None,
        from: Some(ir::ZoneScope::Players {
            players: PlayerSet::One(PlayerRef::CasterOf(spell)),
            zone: EventZone::Hand,
        }),
    } if matches!(spell.as_ref(), ObjectRef::Candidate))
}

/// Whether the description is this spell, cast from the hand of its caster.
pub(super) fn own_spell_cast_from_hand(spells: &ir::ObjectFilter) -> bool {
    use ir::{EventZone, ObjectFilter, ObjectRef, PlayerRef, PlayerSet};
    let ObjectFilter::AllOf(all) = spells else {
        return false;
    };
    let [
        ObjectFilter::Cast {
            by: None,
            from:
                Some(ir::ZoneScope::Players {
                    players: PlayerSet::One(PlayerRef::CasterOf(caster)),
                    zone: EventZone::Hand,
                }),
        },
        ObjectFilter::SameObject(ObjectRef::Source),
    ] = all.as_slice()
    else {
        return false;
    };
    matches!(caster.as_ref(), ObjectRef::Candidate)
}

/// The spells a cast event names.
pub(super) fn spell_filter(
    lowering: &mut Lowering,
    spells: &ir::ObjectFilter,
) -> Lowered<TargetSpecPredicate> {
    spell_filter_for_cast(lowering, spells, false)
}

fn spell_filter_for_cast(
    lowering: &mut Lowering,
    spells: &ir::ObjectFilter,
    controller_cast: bool,
) -> Lowered<TargetSpecPredicate> {
    let named = if matches!(spells, ir::ObjectFilter::Any) {
        Some(TargetSpecPredicate::Spell)
    } else if let ir::ObjectFilter::TargetsAny(recipients) = spells {
        // Check the cast spell's announced targets (601.2c, 601.2i).
        // A later change of target is a different event.
        (lowering.battlefield_only()
            && matches!(
                recipients.as_ref(),
                ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
            ))
        .then_some(TargetSpecPredicate::SpellTargetingSource)
    } else if let ir::ObjectFilter::Not(inner) = spells {
        matches!(
            inner.as_ref(),
            ir::ObjectFilter::CardType(CardType::Creature)
        )
        .then_some(TargetSpecPredicate::SpellNoncreature)
    } else if let ir::ObjectFilter::CardType(card_type) = spells {
        spell_type(card_type).map(|name| match vocabulary::permanent_type(card_type) {
            Some(kind) => TargetSpecPredicate::SpellType(kind),
            None => TargetSpecPredicate::SpellCardTypes(vec![name.to_owned()]),
        })
    } else if let ir::ObjectFilter::Color(color) = spells {
        lowering
            .field("Color", |lowering| vocabulary::color(lowering, color))?
            .map(TargetSpecPredicate::spell_color)
    } else if let ir::ObjectFilter::AnyOf(alternatives) = spells {
        spell_alternatives(alternatives)
    } else if let ir::ObjectFilter::Subtype(kind) = spells {
        vocabulary::spell_subtype_name(kind)
            .map(|name| TargetSpecPredicate::SpellSubtypes(vec![name.to_owned()]))
    } else {
        None
    };
    if let Some(named) = named {
        return Ok(named);
    }
    // The cast event tests any other quality of the spell with the shared
    // object predicate, read from the stack (rules 112.1 and 601.2i).
    let filter = filter::lower_reading(
        lowering,
        &mut Scope::default(),
        filter::Reads {
            source: true,
            card_subtypes: true,
            stack: true,
            on_stack: true,
            names: true,
            // The collector resolves the inputs as a target check does.
            target: true,
            ..filter::Reads::default()
        },
        spells,
    )?;
    // The observer of another zone keeps its own refusal of targets.
    // This fact is supported for the controller cast observer only.
    let on_stack = filter.predicate.as_ref().is_some_and(|predicate| {
        let mut reads_targets = false;
        predicate.visit(&mut |node| {
            reads_targets |= matches!(
                node,
                vizier_rules::ObjectPredicate::TargetsPermanent(_)
                    | vizier_rules::ObjectPredicate::TargetsPlayer(_)
                    | vizier_rules::ObjectPredicate::OnStack(vizier_rules::StackFact::SingleTarget)
            );
        });
        observed_quality(predicate, controller_cast)
            && (!reads_targets || lowering.battlefield_only())
    });
    on_stack
        .then(|| targets::matching(vizier_content_magic::TargetObjectDomain::Spell, filter))
        .flatten()
        .map(|(_, predicate)| predicate)
        .ok_or_else(|| {
            lowering.refuse(
                "ObjectFilter",
                spells,
                NodeCapability::Engine(
                    "trigger subscription that tests its subject with a predicate",
                ),
            )
        })
}

/// The qualities of a spell that the cast observer reads: those of the
/// spell itself, and a comparison with the cards that its source exiled,
/// which the collector reads from the source.
fn observed_quality(predicate: &vizier_rules::ObjectPredicate, companion: bool) -> bool {
    use vizier_rules::ObjectPredicate as P;
    if let P::All(parts) | P::Any(parts) = predicate {
        return parts.iter().all(|part| observed_quality(part, companion));
    }
    matches!(predicate, P::SharesWithExiled { .. })
        || (companion
            && matches!(
                predicate,
                P::KeywordFamily(vizier_rules::KeywordFamilyFact::DoctorsCompanion)
            ))
        || filter::spell_quality(predicate)
}

/// A single cast satisfies the disjunction once, including when it has
/// several matching types or colors (603.2c). List predicates require
/// homogeneous alternatives.
pub(super) fn spell_alternatives(alternatives: &[ir::ObjectFilter]) -> Option<TargetSpecPredicate> {
    use oracle_ir_grammar::model::mtg_types::{SubType, SuperType};
    if matches!(alternatives.first(), Some(ir::ObjectFilter::Color(_))) {
        return vocabulary::color_alternatives(alternatives).map(TargetSpecPredicate::SpellColors);
    }
    // Historic is one predicate over three independent properties (700.6).
    if alternatives.len() == 3
        && alternatives
            .iter()
            .any(|filter| matches!(filter, ir::ObjectFilter::CardType(CardType::Artifact)))
        && alternatives
            .iter()
            .any(|filter| matches!(filter, ir::ObjectFilter::Supertype(SuperType::Legendary)))
        && alternatives
            .iter()
            .any(|filter| matches!(filter, ir::ObjectFilter::Subtype(SubType::Saga)))
    {
        return Some(TargetSpecPredicate::Historic);
    }
    let mut names = Vec::new();
    let cards = matches!(alternatives.first()?, ir::ObjectFilter::CardType(_));
    for alternative in alternatives {
        let name = if cards {
            let ir::ObjectFilter::CardType(kind) = alternative else {
                return None;
            };
            spell_type(kind)?
        } else {
            let ir::ObjectFilter::Subtype(kind) = alternative else {
                return None;
            };
            vocabulary::spell_subtype_name(kind)?
        };
        if !names.iter().any(|other| other == name) {
            names.push(name.to_owned());
        }
    }
    Some(if cards {
        TargetSpecPredicate::SpellCardTypes(names)
    } else {
        TargetSpecPredicate::SpellSubtypes(names)
    })
}

/// The printed name of a card type a spell can have.
fn spell_type(card_type: &CardType) -> Option<&'static str> {
    match card_type {
        CardType::Artifact => Some("Artifact"),
        CardType::Creature => Some("Creature"),
        CardType::Enchantment => Some("Enchantment"),
        CardType::Land => Some("Land"),
        CardType::Planeswalker => Some("Planeswalker"),
        CardType::Instant => Some("Instant"),
        CardType::Sorcery => Some("Sorcery"),
        CardType::Battle
        | CardType::Conspiracy
        | CardType::Dungeon
        | CardType::Kindred
        | CardType::Phenomenon
        | CardType::Plane
        | CardType::Scheme
        | CardType::Vanguard
        | CardType::Rank => None,
    }
}

/// "Whenever you cast a spell, if that spell was kicked": the kicker payment
/// is fixed when the spell is cast (rules 601.2b and 702.33d), so the clause
/// is a quality of the observed spell, and both checks of the "if" agree
/// (rule 603.4).
pub(super) fn kicked_spell(condition: &ir::Condition, trigger: &mut NodeTrigger) -> bool {
    let ir::Condition::ObjectMatches {
        object: ir::ObjectRef::EventSubject,
        filter: ir::ObjectFilter::State(state),
    } = condition
    else {
        return false;
    };
    let fact = if matches!(state, ir::ObjectState::Kicked) {
        ObjectStateFact::Kicked
    } else if matches!(state, ir::ObjectState::KickedTwice) {
        ObjectStateFact::KickedTwice
    } else {
        return false;
    };
    let spec = &mut trigger.spec;
    if spec.event != TriggerEventKind::SpellCast
        || !spec.additional_events.is_empty()
        || !trigger.alternatives.is_empty()
        || spec.object_filter != Some(TargetSpecPredicate::Spell)
    {
        return false;
    }
    spec.object_filter = Some(TargetSpecPredicate::ObjectMatching {
        domain: vizier_content_magic::TargetObjectDomain::Spell,
        predicate: ObjectPredicate::State(fact),
        inputs: Vec::new(),
    });
    true
}

#[cfg(test)]
#[path = "spell_companion_tests.rs"]
mod companion_tests;
