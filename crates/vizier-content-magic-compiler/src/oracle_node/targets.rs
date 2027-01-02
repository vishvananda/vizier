//! Owner of the announcement: targets and modes.

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_rules::{Capability, ObjectPredicate, Operation, Register, SelectorKind, ValueType};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::target_chooser;
use super::target_division::{divided_bounds, division};
use super::target_groups::{self, Shape};
use super::target_relations as relations;
use oracle_ir_grammar::model::mtg_types::CardType;
use oracle_ir_grammar::model::visit::{Visitor, Walk as _};

use super::filter::{self, CardZone, Filter, Input};
use crate::{
    TargetChooser, TargetCountBinding, TargetSpec, TargetSpecPredicate, TargetSpecPredicateInput,
};

/// The target chooser is also the controller named by this predicate. The
/// runtime narrows opponent-controlled candidates to the selected opponent.
pub(super) fn chooser_controlled_creature(target: &ir::TargetSpec) -> Option<TargetSpecPredicate> {
    if !matches!(&target.chooser, Some(ir::PlayerRef::OneOf(players))
        if matches!(players.as_ref(), ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)))
        || !target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
        || target.players.is_some()
    {
        return None;
    }
    let ir::ObjectFilter::AllOf(filters) = &target.filter else {
        return None;
    };
    let controlled = |filter: &ir::ObjectFilter| {
        matches!(filter,
        ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::OneOf(players)))
            if matches!(players.as_ref(), ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)))
    };
    if filters.len() != 2
        || !filters
            .iter()
            .any(|filter| matches!(filter, ir::ObjectFilter::CardType(CardType::Creature)))
        || !filters.iter().any(controlled)
    {
        return None;
    }
    Some(crate::compiler_clause_parts::creature_characteristics(
        Vec::new(),
        crate::TargetSpecControllerRelation::OpponentOfSourceController,
    ))
}

/// Attacking a player excludes creatures attacking that player's
/// planeswalkers or protected battles (rule 508.1b).
pub(crate) fn attacking_controller(target: &ir::TargetSpec) -> Option<TargetSpecPredicate> {
    use ir::{AttackDefenders, ObjectFilter as Filter, PlayerRef, PlayerSet};
    if target.players.is_some()
        || !matches!(&target.kind, ir::TargetKind::Object(domain)
            if domain.kind == ir::ObjectKind::Permanent && domain.zones == [ir::EventZone::Battlefield])
    {
        return None;
    }
    if let Filter::AllOf(filters) = &target.filter
        && filters.len() == 3
        && filters
            .iter()
            .any(|filter| matches!(filter, Filter::CardType(CardType::Creature)))
        && filters.iter().any(|filter| {
            matches!(
                filter,
                Filter::AttackingDefender(defender)
                    if matches!(defender.as_ref(),
                        AttackDefenders::Players(PlayerSet::One(PlayerRef::AbilityController)))
            )
        })
        && filters.iter().any(|filter| {
            matches!(filter, Filter::Not(inner)
            if matches!(inner.as_ref(), Filter::HasKeyword(keyword)
                if matches!(keyword,ir::Keyword::Flying)))
        })
    {
        return Some(TargetSpecPredicate::AttackingSourceControllerCreature {
            excluded_keywords: vec![crate::GrantedKeyword::Flying],
        });
    }
    None
}

/// A numeric predicate reads the value of X announced for this spell or
/// activation. An attachment predicate instead reads its current host.
fn qualified_target(target: &ir::TargetSpec, variable_x: bool) -> Option<TargetSpecPredicate> {
    use ir::{EventZone, ObjectFilter as Filter, ObjectKind};
    let ir::TargetKind::Object(domain) = &target.kind else {
        return None;
    };
    if target.players.is_some() || target.distribute.is_some() {
        return None;
    }
    if domain.kind == ObjectKind::Spell
        && domain.zones == [EventZone::Stack]
        && let Some(predicate) = controlled_spell_excluding_other_ability(&target.filter)
    {
        return Some(predicate);
    }
    if domain.kind == ObjectKind::Spell && domain.zones == [EventZone::Stack] && variable_x {
        return super::vocabulary::announced_numeric_predicate(
            crate::TargetSpecObjectRole::Spell,
            Vec::new(),
            &target.filter,
        );
    }
    // The deployed target predicate retains both the controller's graveyard
    // and the keyword-family qualification of the selected card.
    if domain.kind == ObjectKind::Card
        && domain.zones == [EventZone::Graveyard]
        && let Filter::AllOf(parts) = &target.filter
        && parts.len() == 3
        && parts
            .iter()
            .any(|p| matches!(p, Filter::CardType(CardType::Creature)))
        && parts
            .iter()
            .any(|p| matches!(p, Filter::HasKeywordFamily(ir::KeywordFamily::Mutate)))
        && parts.iter().any(|p| {
            matches!(
                p,
                Filter::InZone(ir::ZoneScope::Players {
                    zone: EventZone::Graveyard,
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                })
            )
        })
    {
        return Some(TargetSpecPredicate::SourceControllerGraveyardCreatureWithMutate);
    }
    if domain.kind == ObjectKind::Card
        && domain.zones == [EventZone::Graveyard]
        && let Filter::AllOf(parts) = &target.filter
        && let [Filter::Subtype(kind), Filter::InZone(zone)]
        | [Filter::InZone(zone), Filter::Subtype(kind)] = parts.as_slice()
        && matches!(kind, oracle_ir_grammar::model::mtg_types::SubType::Arcane)
        && matches!(
            zone,
            ir::ZoneScope::Players {
                zone: EventZone::Graveyard,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController)
            }
        )
    {
        return Some(
            TargetSpecPredicate::SourceControllerZoneCardsWithAnySubtype {
                zone: crate::AbilityZone::Graveyard,
                subtypes: vec!["Arcane".to_owned()],
            },
        );
    }
    // The deployed attachment return action accepts precisely these two
    // graveyard card subtypes. Preserve the zone and subtype operands.
    if domain.kind == ObjectKind::Card
        && domain.zones == [EventZone::Graveyard]
        && let Filter::AllOf(parts) = &target.filter
        && parts.len() == 2
        && parts.iter().any(|part| matches!(part, Filter::InZone(ir::ZoneScope::Players {
            zone: EventZone::Graveyard,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        })))
        && parts.iter().any(|part| matches!(part, Filter::AnyOf(types)
            if types.len() == 2
                && types.iter().any(|t| matches!(t, Filter::Subtype(oracle_ir_grammar::model::mtg_types::SubType::Aura)))
                && types.iter().any(|t| matches!(t, Filter::Subtype(oracle_ir_grammar::model::mtg_types::SubType::Equipment)))))
    {
        return Some(TargetSpecPredicate::SourceControllerZoneCardsWithAnySubtype {
            zone: crate::AbilityZone::Graveyard,
            subtypes: vec!["Aura".to_owned(), "Equipment".to_owned()],
        });
    }
    if domain.kind != ObjectKind::Permanent || domain.zones != [EventZone::Battlefield] {
        return None;
    }
    if let Some(predicate) = entered_this_turn_target(&target.filter) {
        return Some(predicate);
    }
    if matches!(
        target.filter,
        Filter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
    ) {
        return Some(super::cost::controlled_permanent());
    }
    if let Filter::Not(excluded) = &target.filter
        && matches!(excluded.as_ref(), Filter::State(ir::ObjectState::Enchanted))
    {
        return Some(TargetSpecPredicate::PermanentNotEnchanted);
    }
    match creature_refinement(&target.filter) {
        Some(Filter::Not(excluded))
            if matches!(excluded.as_ref(),Filter::SameObject(ir::ObjectRef::AttachedTo(aura))
            if matches!(aura.as_ref(),ir::ObjectRef::Source)) =>
        {
            return Some(TargetSpecPredicate::PermanentTypesOtherThanAttachedObject(
                vec![crate::PermanentType::Creature],
            ));
        }
        Some(Filter::State(ir::ObjectState::FaceDown)) => {
            return Some(TargetSpecPredicate::FaceDownCreature);
        }
        Some(Filter::BlockedByObject(ir::ObjectRef::Source)) => {
            return Some(TargetSpecPredicate::CreatureBlockedBySource);
        }
        _ => {}
    }
    if let Some(predicate) = relative_creature(&target.filter) {
        return Some(predicate);
    }
    // With X targets, a single basic land word names the announced set.
    // A later reference to that word must follow the same text changes.
    if variable_x
        && matches!(target.count, ir::Count::Exactly(ir::Expr::AnnouncedX))
        && let Filter::Subtype(kind) = &target.filter
        && let Some(name) = super::vocabulary::basic_land_type_name(kind)
    {
        return Some(TargetSpecPredicate::PermanentSubtype(name.to_owned()));
    }
    let Filter::AllOf(filters) = &target.filter else {
        return None;
    };
    if variable_x
        && let [Filter::CardType(kind), test] | [test, Filter::CardType(kind)] = filters.as_slice()
    {
        return super::vocabulary::announced_numeric_predicate(
            crate::TargetSpecObjectRole::Permanent,
            vec![super::vocabulary::permanent_type(kind)?],
            test,
        );
    }
    attached_target(filters)
}

/// The catalog can exclude spells targeted by abilities from other named
/// sources of a given permanent type. Each restriction is read from its own
/// filter operand; additional or unrecognized restrictions are refused.
fn controlled_spell_excluding_other_ability(
    filter: &ir::ObjectFilter,
) -> Option<TargetSpecPredicate> {
    use ir::{ObjectFilter as F, ObjectRef, PlayerRef, PlayerSet};
    let F::AllOf(parts) = filter else { return None };
    let [
        F::CardType(spell_type),
        F::Not(excluded),
        F::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
    ] = parts.as_slice()
    else {
        return None;
    };
    let F::TargetedBy(ability) = excluded.as_ref() else {
        return None;
    };
    let F::AbilityOf(source) = ability.as_ref() else {
        return None;
    };
    let F::AllOf(source_parts) = source.as_ref() else {
        return None;
    };
    let [F::CardType(source_type), F::Name(name), F::Not(other)] = source_parts.as_slice() else {
        return None;
    };
    if !matches!(other.as_ref(), F::SameObject(ObjectRef::Source))
        || name.is_empty()
        || name.len() > 180
    {
        return None;
    }
    Some(TargetSpecPredicate::SpellCharacteristics {
        required_types: vec![super::vocabulary::permanent_type(spell_type)?],
        source_controller_only: true,
        excluding_abilities_from_other_sources: Some((
            super::vocabulary::permanent_type(source_type)?,
            name.to_owned(),
        )),
    })
}

#[test]
fn spell_target_exclusion_requires_other_named_source() {
    let input = serde_json::json!({"kind":"AllOf","args":[
        {"kind":"CardType","args":"Artifact"},
        {"kind":"Not","args":{"kind":"TargetedBy","args":{"kind":"AbilityOf","args":{
            "kind":"AllOf","args":[{"kind":"CardType","args":"Creature"},
                {"kind":"Name","args":"Goblin Artisans"},
                {"kind":"Not","args":{"kind":"SameObject","args":{"kind":"Source"}}}]
        }}}},
        {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}}
    ]});
    let parse = |value| serde_json::from_value::<ir::ObjectFilter>(value).unwrap();
    assert!(controlled_spell_excluding_other_ability(&parse(input.clone())).is_some());
    let mut changed = input.clone();
    *changed
        .pointer_mut("/args/1/args/args/args/args/2/args/args/kind")
        .unwrap() = serde_json::json!("EventSubject");
    assert!(controlled_spell_excluding_other_ability(&parse(changed)).is_none());
    let mut changed = input;
    *changed.pointer_mut("/args/2/args/args/kind").unwrap() = serde_json::json!("Active");
    assert!(controlled_spell_excluding_other_ability(&parse(changed)).is_none());
}

/// A candidate's battlefield entry remains a target restriction at resolution.
fn entered_this_turn_target(filter: &ir::ObjectFilter) -> Option<TargetSpecPredicate> {
    let ir::ObjectFilter::AllOf(terms) = filter else {
        return None;
    };
    let mut kind = None;
    let mut tokens_only = false;
    let mut entered = false;
    for term in terms {
        if let ir::ObjectFilter::CardType(card_type) = term
            && kind.is_none()
        {
            kind = Some(super::vocabulary::permanent_type(card_type)?);
        } else if matches!(term, ir::ObjectFilter::Token) && !tokens_only {
            tokens_only = true;
        } else if let ir::ObjectFilter::Condition(condition) = term
            && !entered
            && matches!(
                super::turn_history::history_at_least_one(condition),
                Some(ir::EventSpec::ZoneChange {
                    from: None,
                    to: ir::EventZone::Battlefield,
                    objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Candidate),
                })
            )
        {
            entered = true;
        } else {
            return None;
        }
    }
    if !entered {
        return None;
    }
    Some(TargetSpecPredicate::PermanentEnteredThisTurn {
        types: vec![kind?],
        tokens_only,
    })
}

pub(crate) fn attached_target(filters: &[ir::ObjectFilter]) -> Option<TargetSpecPredicate> {
    use super::vocabulary::{permanent_subtype_name, permanent_type};
    use crate::TargetSpecControllerRelation;
    use ir::{ObjectFilter as Filter, ObjectSet, PlayerRef, PlayerSet};
    let ([Filter::Subtype(subtype), Filter::AttachedTo(attached)]
    | [Filter::AttachedTo(attached), Filter::Subtype(subtype)]) = filters
    else {
        return None;
    };
    let Filter::InSet(objects) = attached.as_ref() else {
        return None;
    };
    let ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter,
    } = objects.as_ref()
    else {
        return None;
    };
    let required_subtypes = vec![permanent_subtype_name(subtype)?.to_owned()];
    if let Filter::AllOf(filters) = filter {
        let ([
            Filter::CardType(kind),
            Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
        ]
        | [
            Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
            Filter::CardType(kind),
        ]) = filters.as_slice()
        else {
            return None;
        };
        return Some(TargetSpecPredicate::PermanentAttachedToTypesByController {
            required_subtypes,
            attached_to_types: vec![permanent_type(kind)?],
            controller: TargetSpecControllerRelation::SourceController,
        });
    }
    let attached_to_types = if let Filter::CardType(kind) = filter {
        vec![permanent_type(kind)?]
    } else if let Filter::AnyOf(kinds) = filter {
        kinds
            .iter()
            .map(|kind| {
                if let Filter::CardType(kind) = kind {
                    permanent_type(kind)
                } else {
                    None
                }
            })
            .collect::<Option<Vec<_>>>()?
    } else {
        return None;
    };
    Some(TargetSpecPredicate::PermanentAttachedToTypes {
        required_subtypes,
        attached_to_types,
    })
}

pub(crate) fn disjoint_creatures(target: &ir::TargetSpec) -> Option<Vec<TargetSpec>> {
    use ir::{DistinctProperty, SelectionConstraint};
    if target.slot.0 != 0
        || target.chooser.is_some()
        || target.distribute.is_some()
        || target.players.is_some()
        || !matches!(
            target.constraints.as_slice(),
            [SelectionConstraint::NoCommonProperty(
                DistinctProperty::CreatureTypes
            )]
        )
        || !matches!(target.count, ir::Count::Exactly(ir::Expr::Constant(2)))
        || !matches!(
            target.filter,
            ir::ObjectFilter::CardType(CardType::Creature)
        )
        || !matches!(&target.kind,ir::TargetKind::Object(domain) if domain.kind == ir::ObjectKind::Permanent && domain.zones == [ir::EventZone::Battlefield])
    {
        return None;
    }
    Some(vec![
        crate::ability_spec::one(TargetSpecPredicate::PermanentTypes(vec![
            crate::PermanentType::Creature,
        ])),
        crate::ability_spec::one(TargetSpecPredicate::CreatureWithoutSharedTypesWithTarget {
            target_group: 1,
        }),
    ])
}

/// The selected side of the blocking relation. The exchange operates on
/// one legal target set, so partial legality cannot move either creature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CombatTargets {
    Attackers,
    Blockers,
    Defender,
    Removed,
    Resolved,
}
/// The defending player is bound inside the controller filter. A
/// generic opponent or a different player binding does not suffice.
fn defending_creature(target: &ir::TargetSpec, attack: bool) -> bool {
    use ir::ObjectFilter as F;
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return false;
    }
    let F::AllOf(filters) = &target.filter else {
        return false;
    };
    let ([F::CardType(CardType::Creature), F::ControlledBy(players)]
    | [F::ControlledBy(players), F::CardType(CardType::Creature)]) = filters.as_slice()
    else {
        return false;
    };
    if attack {
        return matches!(players, ir::PlayerSet::One(ir::PlayerRef::DefendingPlayerOf(source)) if matches!(source.as_ref(), ir::ObjectRef::Source));
    }
    matches!(players, ir::PlayerSet::Matching{binding,condition}
        if matches!(condition.as_ref(),ir::Condition::PlayerState{
            player: ir::PlayerRef::Bound(player), state:ir::PlayerState::PossibleDefender
        } if player.0==binding.0))
}

/// A permanent type controlled by the defender of this source's attack.
fn defending_permanent_type(target: &ir::TargetSpec) -> Option<crate::PermanentType> {
    use ir::ObjectFilter as F;
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    let F::AllOf(filters) = &target.filter else {
        return None;
    };
    let ([F::CardType(kind), F::ControlledBy(players)]
    | [F::ControlledBy(players), F::CardType(kind)]) = filters.as_slice()
    else {
        return None;
    };
    if !matches!(players, ir::PlayerSet::One(ir::PlayerRef::DefendingPlayerOf(source))
        if matches!(source.as_ref(), ir::ObjectRef::Source))
    {
        return None;
    }
    super::vocabulary::permanent_type(kind)
}

fn combat_targets(target: &ir::TargetSpec) -> Option<(CombatTargets, TargetSpec)> {
    use ir::ObjectFilter as F;
    let F::AllOf(filters) = &target.filter else {
        return None;
    };
    if target.slot.0 != 0
        || target.chooser.is_some()
        || target.players.is_some()
        || target.distribute.is_some()
        || !matches!(target.count, ir::Count::Exactly(ir::Expr::Constant(2)))
        || !matches!(&target.kind,ir::TargetKind::Object(domain) if domain.kind == ir::ObjectKind::Permanent && domain.zones == [ir::EventZone::Battlefield])
        || filters.len() != 3
        || !filters
            .iter()
            .any(|f| matches!(f, F::CardType(CardType::Creature)))
    {
        return None;
    }
    let (role, predicate) = match target.constraints.as_slice() {
        [] if filters.iter().any(|f| matches!(f, F::Attacking))
            && filters
                .iter()
                .any(|f| matches!(f, F::State(ir::ObjectState::Blocked))) =>
        {
            (
                CombatTargets::Attackers,
                TargetSpecPredicate::BlockedAttackingCreature,
            )
        }
        [ir::SelectionConstraint::CommonProperty(ir::DistinctProperty::Controllers)]
            if filters.iter().any(|f| matches!(f, F::Blocking))
                && filters.iter().any(|f| {
                    matches!(
                        f,
                        F::ControlledBy(ir::PlayerSet::OpponentsOf(
                            ir::PlayerRef::AbilityController
                        ))
                    )
                }) =>
        {
            (
                CombatTargets::Blockers,
                TargetSpecPredicate::SameController(Box::new(
                    TargetSpecPredicate::BlockingCreatureControlledBy(
                        crate::TargetSpecControllerRelation::OpponentOfSourceController,
                    ),
                )),
            )
        }
        _ => return None,
    };
    Some((
        role,
        TargetSpec {
            minimum: 2,
            maximum: 2,
            count_binding: TargetCountBinding::Fixed,
            predicate,
            distinct: true,
            chooser: TargetChooser::AbilityController,
        },
    ))
}

/// Lower the announced targets and bind each one for the body.
pub fn lower_announcement(
    lowering: &mut Lowering,
    scope: &mut Scope,
    announcement: &ir::Announcement,
    count_x: bool,
) -> Lowered<Vec<TargetSpec>> {
    lower_announcement_with_object_groups(lowering, scope, announcement, count_x, false)
}

/// Bind singleton object targets as legal sets for a body that consumes
/// independently legal target identities. Scalar-only consumers must refuse
/// these bindings until they can express their own partial-legality behavior.
pub(super) fn lower_announcement_with_object_groups(
    lowering: &mut Lowering,
    scope: &mut Scope,
    announcement: &ir::Announcement,
    count_x: bool,
    singleton_groups: bool,
) -> Lowered<Vec<TargetSpec>> {
    let specs = announced(lowering, scope, announcement, count_x, singleton_groups)?;
    // Every frame announces here, so a copy of a target can read this.
    Ok(specs)
}

fn announced(
    lowering: &mut Lowering,
    scope: &mut Scope,
    announcement: &ir::Announcement,
    count_x: bool,
    singleton_groups: bool,
) -> Lowered<Vec<TargetSpec>> {
    if scope.resolution == super::bindings::Resolution::Spell
        && single_target(announcement).is_some_and(|target| defending_creature(target, false))
    {
        scope.bindings.combat_targets = Some(CombatTargets::Defender);
        return Ok(vec![crate::ability_spec::one(
            TargetSpecPredicate::DefendingPlayerCreature,
        )]);
    }
    let modes = match &announcement.modes {
        None => Ok(()),
        Some(modes) => Err(lowering.field("modes", |lowering| {
            // A frame that reads no modes reaches an announcement of them,
            // as for a target of two kinds inside a mode.
            let gap = super::frame::mode_gap(modes)
                .unwrap_or("a mode choice inside a mode or an instruction");
            lowering.refuse("ModeSelection", modes, NodeCapability::Engine(gap))
        })),
    };
    if modes.is_ok()
        && let [target] = announcement.targets.as_slice()
        && empty_creature_group(target)
    {
        scope.bindings.empty_creature_group = Some(target.slot.0);
        return Ok(Vec::new());
    }
    if modes.is_ok()
        && scope.resolution == super::bindings::Resolution::Activated
        && let [target] = announcement.targets.as_slice()
        && let Some((role, pair)) = combat_targets(target)
    {
        scope.bindings.combat_targets = Some(role);
        return Ok(vec![pair]);
    }
    if modes.is_ok()
        && let [target] = announcement.targets.as_slice()
        && let Some(pair) = disjoint_creatures(target)
    {
        // The two members share an AST slot. Each is a separate target
        // in the engine so the second predicate can read the first.
        for index in 0..2 {
            let register = scope.emitter.target(ValueType::Target);
            scope.bindings.bind_target(0, index, register, true);
            scope.emitter.require(Capability::TargetValidation);
            scope.emitter.push(Operation::ValidateTarget {
                target: register,
                target_spec: u32::from(index) + 1,
            });
        }
        return Ok(pair);
    }
    if modes.is_ok()
        && let [target] = announcement.targets.as_slice()
        && let Some(pair) = fixed_player_pair(scope, target)
    {
        return Ok(vec![pair]);
    }
    scope.bindings.slot_base = announcement
        .targets
        .iter()
        .map(|target| target.slot.0)
        .min()
        .unwrap_or(0);
    // When another slot takes the additional targets, the first one
    // can become illegal independently. Bind it as its own legal set.
    let singleton_groups = singleton_groups
        || (lowering.multikicker
            && scope.resolution == super::bindings::Resolution::Spell
            && announcement
                .targets
                .iter()
                .any(|target| super::target_count_announced::per_kick(&target.count).is_some()));
    let mut position = 0;
    let targets = lowering.each("targets", &announcement.targets, |lowering, target| {
        if scope.attachment_return_group.is_some() {
            return Err(lowering.refuse(
                "TargetSpec",
                target,
                NodeCapability::Slot("single attachment target group"),
            ));
        }
        position += 1;
        lower_target(
            lowering,
            scope,
            target,
            position,
            count_x && announcement.targets.len() == 1,
            singleton_groups,
        )
    });
    modes?;
    let targets = targets?;
    // The game draws an ability's targets when it has no other group.
    if targets.len() > 1
        && targets
            .iter()
            .any(|spec| spec.chooser == TargetChooser::Random)
    {
        return Err(lowering.refuse(
            "Announcement",
            announcement,
            NodeCapability::Slot("random target beside other targets"),
        ));
    }
    // An absent first group is read as all targets of the ability.
    let sole = scope.bindings.mixed_targets.is_some_and(|(slot, ..)| {
        slot == 0 && targets.first().is_some_and(|spec| spec.minimum == 0)
    });
    if sole && targets.len() != 1 {
        return Err(lowering.refuse(
            "Announcement",
            announcement,
            NodeCapability::Slot("mixed target group with other groups"),
        ));
    }
    if targets.len() > 1
        && targets
            .iter()
            .any(|spec| spec.count_binding != TargetCountBinding::Fixed || per_player(spec.chooser))
    {
        return Err(lowering.refuse(
            "Announcement",
            announcement,
            NodeCapability::Binding("single variable group"),
        ));
    }
    if matches!(
        scope.counter_control,
        Some(super::bindings::CounterControl::Announced { .. })
    ) && targets.len() != 2
    {
        return Err(lowering.refuse(
            "Announcement",
            announcement,
            NodeCapability::Binding("two target groups"),
        ));
    }
    if matches!(
        scope.counter_control,
        Some(super::bindings::CounterControl::Candidate(_))
    ) {
        scope.counter_control = None;
    }
    Ok(targets)
}

/// The host an Aura's enchant ability names. The Aura spell targets it
/// (rule 303.4a) and enters attached to it as the spell resolves (rule
/// 608.3b); the enchant ability restricts what the Aura can target and
/// enchant (rule 702.5a).
pub fn lower_enchant(
    lowering: &mut Lowering,
    scope: &mut Scope,
    hosts: &ir::EnchantHosts,
) -> Lowered<TargetSpec> {
    let predicate = match hosts {
        ir::EnchantHosts::Permanents(ir::ObjectFilter::Subtype(kind))
            if let Some(subtype) = super::vocabulary::basic_land_type_name(kind)
                .or_else(|| super::vocabulary::creature_type_name(kind)) =>
        {
            Some(TargetSpecPredicate::PermanentSubtype(subtype.to_owned()))
        }
        ir::EnchantHosts::Permanents(filter) if noncommander_creature(filter) => {
            Some(TargetSpecPredicate::NonCommanderCreature)
        }
        ir::EnchantHosts::Permanents(filter) if another_aura(filter) => {
            Some(TargetSpecPredicate::CreatureWithAttachedAura)
        }
        ir::EnchantHosts::Permanents(filter) => target_predicate(
            &ir::TargetKind::Object(ir::ObjectDomain::permanent()),
            None,
            lowering.field("Permanents", |lowering| {
                filter::lower_filter(lowering, scope, filter)
            })?,
        )
        .map(|(_, predicate)| predicate),
        ir::EnchantHosts::Players(players) => {
            target_predicate(&ir::TargetKind::Player, Some(players), Filter::default())
                .map(|(_, predicate)| predicate)
        }
        ir::EnchantHosts::GraveyardCards { .. } if super::arrival::creature_card(hosts) => {
            Some(TargetSpecPredicate::ZoneCards {
                zone: crate::AbilityZone::Graveyard,
                card_types: vec![crate::PermanentType::Creature],
                required_supertypes: Vec::new(),
                required_subtypes: Vec::new(),
            })
        }
        ir::EnchantHosts::GraveyardCards { .. } => {
            return Err(lowering.refuse(
                "EnchantHosts",
                hosts,
                NodeCapability::Engine("an Aura that enchants a card in a graveyard"),
            ));
        }
    };
    let Some(predicate) = predicate else {
        return Err(lowering.refuse(
            "EnchantHosts",
            hosts,
            NodeCapability::Engine("target predicate"),
        ));
    };
    // The program checks the host, a player, permanent or card, as one
    // target value; the engine attaches the Aura to it.
    let register = scope.emitter.target(ValueType::Target);
    scope.bindings.bind_target(
        0,
        0,
        register,
        matches!(hosts, ir::EnchantHosts::Permanents(_)),
    );
    scope.emitter.require(Capability::TargetValidation);
    scope.emitter.push(Operation::ValidateTarget {
        target: register,
        target_spec: 1,
    });
    Ok(TargetSpec {
        count_binding: TargetCountBinding::Fixed,
        minimum: 1,
        maximum: 1,
        predicate,
        distinct: true,
        chooser: TargetChooser::AbilityController,
    })
}

/// The fixed target predicate retains both the creature type and the
/// commander exclusion when the Aura is cast and while it is attached.
pub(super) fn noncommander_creature(filter: &ir::ObjectFilter) -> bool {
    let ir::ObjectFilter::AllOf(parts) = filter else {
        return false;
    };
    parts.len() == 2
        && parts
            .iter()
            .any(|part| matches!(part, ir::ObjectFilter::CardType(CardType::Creature)))
        && parts.iter().any(|part| {
            matches!(part, ir::ObjectFilter::Not(inner)
            if matches!(inner.as_ref(), ir::ObjectFilter::State(ir::ObjectState::Commander)))
        })
}

fn captured_recipient_creature(scope: &Scope, target: &ir::TargetSpec) -> bool {
    // The damage observer retains the recipient through target selection;
    // it is not the controller of either the Aura or its host.
    scope.subject_role == super::event_subject::Role::AttachedDamagePlayer
        && target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
        && target.players.is_none()
        && target.distribute.is_none()
        && matches!(
            creature_refinement(&target.filter),
            Some(ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                ir::PlayerRef::EventSubject
            )))
        )
}

/// The event collector keeps the damaged player and total through targeting.
fn captured_token_damage_spell(scope: &Scope, target: &ir::TargetSpec) -> bool {
    use ir::{
        Comparison, EventZone, Expr, NumberTest, ObjectFilter as F, PlayerRef, PlayerSet, Property,
        ZoneScope,
    };
    if scope.subject_role != super::event_subject::Role::TokenCombatDamagePlayer
        || !target_domain(target, &ir::ObjectKind::Card, EventZone::Graveyard)
        || target.players.is_some()
        || target.distribute.is_some()
    {
        return false;
    }
    let F::AllOf(filters) = &target.filter else {
        return false;
    };
    filters.len() == 3
        && filters.iter().any(|f| {
            matches!(f, F::AnyOf(types)
            if matches!(types.as_slice(),
                [F::CardType(CardType::Instant), F::CardType(CardType::Sorcery)]
                | [F::CardType(CardType::Sorcery), F::CardType(CardType::Instant)]))
        })
        && filters.iter().any(|f| {
            matches!(
                f,
                F::InZone(ZoneScope::Players {
                    zone: EventZone::Graveyard,
                    players: PlayerSet::One(PlayerRef::EventSubject)
                })
            )
        })
        && filters.iter().any(|f| {
            matches!(
                f,
                F::Property {
                    property: Property::ManaValue,
                    test: NumberTest::Compare {
                        comparison: Comparison::Equal,
                        value: Expr::EventAmount
                    }
                }
            )
        })
}

/// One target slot: its count, predicate and binding.
/// Up to zero creatures is a known empty set, with no player decision
/// or target-validation parameter. The exclusion of the source is immaterial.
fn empty_creature_group(target: &ir::TargetSpec) -> bool {
    use ir::ObjectFilter as Filter;
    if !matches!(target.count, ir::Count::UpTo(ir::Expr::Constant(0)))
        || !target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
        || target.players.is_some()
        || target.distribute.is_some()
        || !target.constraints.is_empty()
        || target.chooser.is_some()
    {
        return false;
    }
    matches!(target.filter, Filter::CardType(CardType::Creature))
        || matches!(&target.filter, Filter::AllOf(parts)
            if matches!(parts.as_slice(), [Filter::CardType(CardType::Creature), Filter::Not(other)]
                if matches!(other.as_ref(), Filter::SameObject(ir::ObjectRef::Source))))
}

fn target_count(
    lowering: &mut Lowering,
    scope: &mut Scope,
    target: &ir::TargetSpec,
    count_x: bool,
    chooser: &mut TargetChooser,
    limit: &mut Option<crate::TargetSpecPredicateInput>,
    exact: &mut Option<vizier_content_magic::TargetRelation<TargetSpecPredicateInput>>,
) -> Lowered<(u16, u16, TargetCountBinding)> {
    if let Some(total) = &target.distribute {
        let (total, _) = super::target_division::stated_total(total);
        // "N damage divided among X targets": the chosen X is the number of
        // targets, and each takes at least one (rule 601.2d).
        if count_x
            && matches!(target.count, ir::Count::Exactly(ir::Expr::AnnouncedX))
            && matches!(total, ir::Expr::Constant(_))
        {
            return lower_count(lowering, scope, &target.count, count_x);
        }
        if let Some((minimum, maximum)) = divided_bounds(&target.count, total) {
            return Ok((minimum, maximum, TargetCountBinding::Fixed));
        }
        // A number that the game counts bounds the group, and so it is
        // the number that the announcement divides.
        if super::target_division::counted_total(&target.count, total)
            && let Some(input) = lowering.trial(|lowering| count_input(lowering, scope, total))
        {
            *limit = Some(input);
            return Ok((
                0,
                vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                TargetCountBinding::Fixed,
            ));
        }
        return Err(lowering.refuse(
            "Count",
            &target.count,
            NodeCapability::Binding("distribution total"),
        ));
    }
    if let ir::Count::PerPlayer { players, each } = &target.count
        && let Some(groups) = per_player_chooser(players)
        && let ir::Count::UpTo(ir::Expr::Constant(1)) | ir::Count::Exactly(ir::Expr::Constant(1)) =
            each.as_ref()
        && scope.resolution != super::bindings::Resolution::Other
    {
        *chooser = groups;
        let least = u16::from(matches!(each.as_ref(), ir::Count::Exactly(_)));
        return Ok((least, 1, TargetCountBinding::Fixed));
    }
    if lowering.multikicker
        && lowering.mana_x
        && scope.resolution == super::bindings::Resolution::Spell
        && let Some(base) = super::target_count_announced::per_kick(&target.count)
    {
        *exact = Some(vizier_content_magic::TargetRelation::AdditionalPerKick);
        return Ok((
            base,
            vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            TargetCountBinding::Fixed,
        ));
    }
    // "X target creatures" beside other targets, and "that many": the engine
    // reads both bounds of the group as the targets are chosen.
    if let Some(value) = computed_exact(&target.count, count_x)
        && let Some(input) = super::target_count_announced::read(value, scope)
            .or_else(|| lowering.trial(|lowering| count_input(lowering, scope, value)))
    {
        *exact = Some(vizier_content_magic::TargetRelation::ExactCount(input));
        return Ok((
            0,
            vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            TargetCountBinding::Fixed,
        ));
    }
    // "Up to X targets": the group takes the printed bounds, and the engine
    // reads the number as the targets are chosen.
    if let Some(value) = computed_maximum(&target.count, scope)
        && let Some(input) = super::target_count_announced::read(value, scope)
            .or_else(|| source_kicks(value))
            .or_else(|| lowering.trial(|lowering| count_input(lowering, scope, value)))
    {
        *limit = Some(input);
        return Ok((
            0,
            vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            TargetCountBinding::Fixed,
        ));
    }
    lower_count(lowering, scope, &target.count, count_x)
}

/// "The number of times this was kicked", which the announcement reads from
/// the source itself.
fn source_kicks(value: &ir::Expr) -> Option<crate::TargetSpecPredicateInput> {
    matches!(value, ir::Expr::TimesKicked(ir::ObjectRef::Source))
        .then_some(crate::TargetSpecPredicateInput::SourceTimesKicked)
}

/// The players who each take a target group of their own.
fn per_player_chooser(players: &ir::PlayerSet) -> Option<TargetChooser> {
    if matches!(players, ir::PlayerSet::All) {
        return Some(TargetChooser::AbilityControllerForEachPlayer);
    }
    matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    )
    .then_some(TargetChooser::AbilityControllerForEachOpponent)
}

/// Whether the group of this chooser is repeated for each of several players.
pub(super) fn per_player(chooser: TargetChooser) -> bool {
    matches!(
        chooser,
        TargetChooser::AbilityControllerForEachOpponent
            | TargetChooser::AbilityControllerForEachPlayer
    )
}

/// The number that an exact count names and no printed bound states. One
/// group whose chosen X is the whole count keeps its own binding.
fn computed_exact(count: &ir::Count, count_x: bool) -> Option<&ir::Expr> {
    let ir::Count::Exactly(value) = count else {
        return None;
    };
    let own_binding = matches!(value, ir::Expr::AnnouncedX) && count_x;
    (!matches!(value, ir::Expr::Constant(_)) && !own_binding).then_some(value)
}

/// What the engine reads for a computed count of targets.
fn count_input(
    lowering: &mut Lowering,
    scope: &mut Scope,
    value: &ir::Expr,
) -> Lowered<crate::TargetSpecPredicateInput> {
    use super::filter_number::Bound;
    // The read makes the trigger store the amount, which the announcement
    // then takes from the ability.
    if matches!(value, ir::Expr::EventAmount)
        && scope.resolution == super::bindings::Resolution::Triggered
    {
        super::values::lower_int(lowering, scope, value)?;
        return Ok(crate::TargetSpecPredicateInput::EventAmount);
    }
    // A reflexive ability counts with a number that its creator captured:
    // the first capture, which the announcement reads as an event amount
    // (rules 603.12 and 601.2c).
    if lowering
        .lifting
        .as_ref()
        .is_some_and(|lifting| lifting.numbers.is_empty())
        && super::receipt_value::read(lowering, scope, value).is_some()
    {
        return Ok(crate::TargetSpecPredicateInput::EventAmount);
    }
    match super::target_bound::lower(lowering, scope, value)? {
        Bound::Announced => Ok(crate::TargetSpecPredicateInput::ChosenX),
        Bound::Counted(value) => Ok(crate::TargetSpecPredicateInput::Counted(value)),
        Bound::EventObject(number) => Ok(crate::TargetSpecPredicateInput::EventObject(number)),
        Bound::Captured => Ok(crate::TargetSpecPredicateInput::EventAmount),
        Bound::Printed(_) | Bound::Computed(_) => Err(lowering.refuse(
            "Expr",
            value,
            NodeCapability::Engine("target count that the game computes at announcement"),
        )),
    }
}

/// The number of an "up to" count that the game computes. The counters on the
/// source of an activated ability keep their own binding.
fn computed_maximum<'count>(count: &'count ir::Count, scope: &Scope) -> Option<&'count ir::Expr> {
    let ir::Count::UpTo(value) = count else {
        return None;
    };
    let printed = matches!(value, ir::Expr::Constant(_));
    let source_counters = matches!(value, ir::Expr::CountCounters { .. })
        && scope.resolution == super::bindings::Resolution::Activated;
    (!printed && !source_counters).then_some(value)
}

/// Whether the body names a target player after the first by its place.
pub(super) fn names_members(program: &ir::Program) -> bool {
    struct Named(bool);
    impl Visitor for Named {
        fn player_ref(&mut self, player: &ir::PlayerRef) -> bool {
            self.0 |= matches!(player, ir::PlayerRef::Target { index, .. } if *index > 0);
            !self.0
        }
    }
    let mut named = Named(false);
    program.walk(&mut named);
    named.0
}

/// A fixed pair has two indexed player parameters in the same group.
/// Legality is checked against the same target predicate for each index. The
/// body of a trigger that only reads the players together keeps its group.
fn fixed_player_pair(scope: &mut Scope, target: &ir::TargetSpec) -> Option<TargetSpec> {
    let paired = matches!(
        scope.resolution,
        super::bindings::Resolution::Activated | super::bindings::Resolution::Spell
    ) || scope.resolution == super::bindings::Resolution::Triggered
        && scope.bindings.names_members;
    if !paired
        || target.slot.0 != 0
        || !matches!(target.kind, ir::TargetKind::Player)
        || !matches!(target.players, Some(ir::PlayerSet::All))
        || !matches!(target.count, ir::Count::Exactly(ir::Expr::Constant(2)))
        || !matches!(target.filter, ir::ObjectFilter::Any)
        || !target.constraints.is_empty()
        || target.chooser.is_some()
        || target.distribute.is_some()
        || scope.bindings.announces()
    {
        return None;
    }
    scope.emitter.require(Capability::TargetValidation);
    for index in 0..2 {
        let player = scope.emitter.target(ValueType::Player);
        scope
            .bindings
            .bind_target(target.slot.0, index, player, false);
        scope.emitter.push(Operation::ValidateTarget {
            target: player,
            target_spec: 1,
        });
    }
    Some(TargetSpec {
        count_binding: TargetCountBinding::Fixed,
        minimum: 2,
        maximum: 2,
        predicate: TargetSpecPredicate::Player,
        distinct: true,
        chooser: TargetChooser::AbilityController,
    })
}

fn special_target(
    lowering: &mut Lowering,
    scope: &mut Scope,
    target: &ir::TargetSpec,
    position: u32,
) -> Option<(ValueType, TargetSpecPredicate)> {
    if target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) && target.players.is_none()
        && target.chooser.is_none()
        && target.distribute.is_none()
        && matches!(target.count, ir::Count::Exactly(ir::Expr::Constant(1)))
        && target.constraints.is_empty()
        && let ir::ObjectFilter::AllOf(filters) = &target.filter
        && let [
            ir::ObjectFilter::OwnedBy(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)),
            ir::ObjectFilter::Not(excluded),
        ] = filters.as_slice()
        && matches!(excluded.as_ref(), ir::ObjectFilter::Token)
    {
        return Some((
            ValueType::Target,
            super::flow::exile_payment::opponent_owned(),
        ));
    }
    if target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) && target.players.is_none()
        && target.chooser.is_none()
        && target.distribute.is_none()
        && matches!(target.count, ir::Count::Exactly(ir::Expr::Constant(1)))
        && active_player_nonwall(&target.filter)
    {
        return Some((
            ValueType::Target,
            TargetSpecPredicate::ActivePlayerContinuousCreatureWithoutSubtype("Wall".to_owned()),
        ));
    }
    if target_domain(target, &ir::ObjectKind::Card, ir::EventZone::Ante)
        && matches!(target.filter, ir::ObjectFilter::Any)
        && target.players.is_none()
    {
        return Some((ValueType::Target, TargetSpecPredicate::AnteCard));
    }
    if paid_attached_exclusion(scope, target) {
        return Some((
            ValueType::Target,
            TargetSpecPredicate::PermanentTypesOtherThanAttachedObject(vec![
                crate::PermanentType::Creature,
            ]),
        ));
    }
    if captured_token_damage_spell(scope, target) {
        return Some((
            ValueType::Target,
            TargetSpecPredicate::CapturedCombatDamageGraveyardSpell,
        ));
    }
    if captured_recipient_creature(scope, target) {
        return Some((
            ValueType::Target,
            TargetSpecPredicate::CapturedDamageRecipientCreature,
        ));
    }
    if matches!(
        scope.event_player,
        super::bindings::EventPlayer::Defender(_)
    ) && target.players.is_none()
        && target.chooser.is_none()
        && target.distribute.is_none()
        && matches!(target.count, ir::Count::Exactly(ir::Expr::Constant(1)))
        && defending_creature(target, true)
    {
        return Some((
            ValueType::Target,
            TargetSpecPredicate::DefendingPlayerCreature,
        ));
    }
    if matches!(
        scope.event_player,
        super::bindings::EventPlayer::Defender(_)
    ) && target.players.is_none()
        && target.chooser.is_none()
        && target.distribute.is_none()
        && matches!(target.count, ir::Count::Exactly(ir::Expr::Constant(1)))
        && let Some(kind) = defending_permanent_type(target)
    {
        return Some((
            ValueType::Target,
            TargetSpecPredicate::DefendingPlayerPermanentTypes(vec![kind]),
        ));
    }
    if let Some(predicate) = distinct_from_target(lowering, scope, target, position) {
        return Some((ValueType::Target, predicate));
    }
    if let Some(stack) = super::stack_target::predicate(target)
        .or_else(|| chooser_controlled_creature(target))
        .or_else(|| attacking_controller(target))
        .or_else(|| combat_opponent(target))
        .or_else(|| qualified_target(target, scope.variable_x))
    {
        return Some((ValueType::Target, stack));
    }

    None
}

/// The kinds that a target on the stack admits when an ability can be one
/// (rules 112.1 and 113.1). A target that only a spell can be keeps the spell
/// domain.
fn ability_kinds(kind: &ir::TargetKind) -> Option<vizier_content_magic::StackKinds> {
    use vizier_content_magic::StackKinds;
    let ir::TargetKind::Object(domain) = kind else {
        return None;
    };
    if domain.zones != [ir::EventZone::Stack] {
        return None;
    }
    match domain.kind {
        ir::ObjectKind::Ability => {
            StackKinds::from_bits(StackKinds::ACTIVATED.bits() | StackKinds::TRIGGERED.bits())
        }
        ir::ObjectKind::Any => Some(StackKinds::ALL),
        ir::ObjectKind::Permanent | ir::ObjectKind::Spell | ir::ObjectKind::Card => None,
    }
}

/// Whether one target can be a spell or a permanent (rule 115.1).
pub(super) fn spell_or_permanent(kind: &ir::TargetKind) -> bool {
    matches!(kind, ir::TargetKind::Object(domain)
    if domain.kind == ir::ObjectKind::Any
        && matches!(
            domain.zones.as_slice(),
            [ir::EventZone::Stack, ir::EventZone::Battlefield]
                | [ir::EventZone::Battlefield, ir::EventZone::Stack]
        ))
}

/// Whether the shared predicate answers for a candidate on the stack. The
/// engine keeps no Adventure for a copy, and a spell can be a copy.
fn readable_on_stack(predicate: &ObjectPredicate) -> bool {
    !filter::reads_adventure(predicate)
}

/// A spell or ability on the stack that the older stack forms do not state:
/// the whole filter is the shared predicate.
pub(super) fn stack_object_matching(
    kinds: vizier_content_magic::StackKinds,
    filter: Filter,
) -> Option<(ValueType, TargetSpecPredicate)> {
    let matching = match filter.predicate {
        None => None,
        // A spell or ability on the stack has no permanent state.
        Some(predicate) if readable_on_stack(&predicate) && filter::spell_quality(&predicate) => {
            Some(Box::new(crate::ability_spec::SelectionPredicateSpec {
                predicate,
                inputs: target_inputs(filter.inputs)?,
            }))
        }
        Some(_) => return None,
    };
    Some((
        ValueType::Target,
        TargetSpecPredicate::StackObject {
            kinds,
            spell_types: Vec::new(),
            sole: None,
            controller: None,
            source_types: Vec::new(),
            matching,
        },
    ))
}

/// One target that is a spell or a permanent. A filter that adds no
/// condition accepts both.
fn spell_or_permanent_matching(mut filter: Filter) -> Option<(ValueType, TargetSpecPredicate)> {
    filter
        .predicate
        .get_or_insert_with(|| ObjectPredicate::All(Vec::new()));
    if !filter.predicate.as_ref().is_some_and(readable_on_stack) {
        return None;
    }
    matching(
        vizier_content_magic::TargetObjectDomain::SpellOrPermanent,
        filter,
    )
}

/// What a target filter can read. A card target is no permanent and no
/// spell, so its subtypes and the costs that it prints are those of a card,
/// and a card of the graveyard domain can be asked how it arrived.
pub(super) fn target_reads(kind: &ir::TargetKind) -> filter::Reads {
    let card = matches!(kind, ir::TargetKind::Object(domain)
    if domain.kind == ir::ObjectKind::Card);
    let graveyard = matches!(kind, ir::TargetKind::Object(domain)
    if domain.kind == ir::ObjectKind::Card && domain.zones == [ir::EventZone::Graveyard]);
    let spell = matches!(kind, ir::TargetKind::Object(domain)
    if domain.kind == ir::ObjectKind::Spell && domain.zones == [ir::EventZone::Stack]);
    let either = spell_or_permanent(kind);
    let on_stack = spell || either || ability_kinds(kind).is_some();
    filter::Reads {
        zone: true,
        source: true,
        names: true,
        card_subtypes: card || on_stack,
        arrivals: graveyard,
        exile: matches!(kind, ir::TargetKind::Object(domain)
            if domain.kind == ir::ObjectKind::Card && domain.zones == [ir::EventZone::Exile]),
        stack: on_stack,
        on_stack,
        spell_or_permanent: either,
        spell_target: spell,
        controlled_target: spell
            || matches!(kind, ir::TargetKind::Object(domain)
                if domain.kind == ir::ObjectKind::Permanent
                    && domain.zones == [ir::EventZone::Battlefield]),
        target: true,
        ..filter::Reads::default()
    }
}

/// Bind one announced target to the next target parameter of the program and
/// record what later readers may assume of it.
fn announce_single_target(
    scope: &mut Scope,
    target: &ir::TargetSpec,
    position: u32,
    minimum: u16,
    (value_type, predicate, permanent): (ValueType, &TargetSpecPredicate, bool),
) {
    let register = scope.emitter.target(value_type);
    bind_graveyard_target(scope, predicate, register);
    note_card_target(scope, target, register);
    super::zone_groups::note_group(scope, target);
    if minimum == 0 {
        scope.bindings.optional_groups.insert(target.slot.0);
    }
    if *predicate == TargetSpecPredicate::OpponentPlayer {
        scope.bindings.opponent_targets.insert(register);
    }
    if *predicate == TargetSpecPredicate::AnteCard {
        scope.bindings.ante_targets.insert(register);
    }
    if spell_or_permanent(&target.kind) {
        scope.bindings.spell_or_permanent_targets.insert(register);
    }
    if target_domain(target, &ir::ObjectKind::Spell, ir::EventZone::Stack) {
        scope.bindings.spell_targets.insert(register);
    }
    if matches!(&target.kind, ir::TargetKind::Object(domain) if domain.zones == [ir::EventZone::Stack])
    {
        scope.bindings.stack_targets.insert(register);
        if super::retarget::has_single_target(&target.filter) {
            scope.bindings.sole_stack_targets.insert(register);
        }
    }
    if super::earthbend_target(target) {
        scope.land_targets.insert(target.slot.0);
    }
    if permanent
        && (matches!(&target.filter, ir::ObjectFilter::CardType(CardType::Land))
            || matches!(&target.filter, ir::ObjectFilter::AllOf(filters) if filters.iter().any(|filter| matches!(filter, ir::ObjectFilter::CardType(CardType::Land)))))
    {
        scope.land_type_targets.insert(target.slot.0);
    }
    if target.slot.0 == 0 && permanent {
        scope.bindings.active_player_target = matches!(
            predicate,
            TargetSpecPredicate::ActivePlayerContinuousCreatureWithoutSubtype(_)
        );
        scope.bindings.first_target_type = single_required_type(predicate);
        scope.bindings.ordinary_creature_target = minimum == 1
            && *predicate
                == TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature]);
    }
    if *predicate == TargetSpecPredicate::FaceDownCreature {
        scope.bindings.face_down_targets.insert(register);
    }
    if *predicate == TargetSpecPredicate::SpellWithSingleTarget {
        scope.bindings.single_target_spell = Some(register);
    }
    scope
        .bindings
        .bind_target(target.slot.0, 0, register, permanent);
    scope.emitter.require(Capability::TargetValidation);
    scope.emitter.push(Operation::ValidateTarget {
        target: register,
        target_spec: position,
    });
}

/// Bind the one required mixed object target after both kind predicates have
/// been lowered. Do not infer narrower stack or permanent facts from it.
pub(super) fn bind_mixed_object(scope: &mut Scope) {
    let register = scope.emitter.target(ValueType::Target);
    scope.bindings.bind_target(0, 0, register, false);
    scope.bindings.spell_or_permanent_targets.insert(register);
    scope.emitter.require(Capability::TargetValidation);
    scope.emitter.push(Operation::ValidateTarget {
        target: register,
        target_spec: 1,
    });
}

/// A slot of players, narrowed by nothing but the set it names.
fn tests_a_player(target: &ir::TargetSpec) -> bool {
    matches!(target.kind, ir::TargetKind::Player) && matches!(target.filter, ir::ObjectFilter::Any)
}

fn lower_target(
    lowering: &mut Lowering,
    scope: &mut Scope,
    target: &ir::TargetSpec,
    position: u32,
    count_x: bool,
    singleton_groups: bool,
) -> Lowered<TargetSpec> {
    if let Some((rest, stated)) = relations::of_earlier_slots(scope, target) {
        let mut spec = lower_target(lowering, scope, &rest, position, count_x, singleton_groups)?;
        for relation in stated {
            spec.predicate = relations::related(spec.predicate, relation);
        }
        super::zone_groups::note_player_graveyard(scope, target);
        return Ok(spec);
    }
    if position == 1 {
        scope.first_target_of_opponent = target_chooser::one_of_opponent(target);
    }
    let mut chooser = TargetChooser::AbilityController;
    let mut limit = None;
    let mut exact = None;
    let count = lowering.field("count", |lowering| {
        target_count(
            lowering,
            scope,
            target,
            count_x,
            &mut chooser,
            &mut limit,
            &mut exact,
        )
    });
    let predicate = lowering.field("filter", |lowering| {
        if let Some(resolved) = special_target(lowering, scope, target, position) {
            return Ok(Some(resolved));
        }
        let reads = target_reads(&target.kind);
        // A domain can name the graveyard even when the filter adds no
        // zone condition, as in "target card from a graveyard".
        let graveyard = reads.arrivals;
        let lowered = if let Some(rest) = exiled_with_source_filter(target) {
            let mut predicate = filter::lower_target_reading(lowering, scope, reads, &rest)?;
            if predicate.zone.is_none() || matches!(predicate.zone, Some(CardZone::Exile)) {
                predicate.zone = None;
                // A predicate has no empty form, and a card is no token
                // (rule 111.7).
                if predicate.predicate.is_none() {
                    predicate.predicate =
                        Some(ObjectPredicate::Not(Box::new(ObjectPredicate::Token)));
                }
                matching(
                    vizier_content_magic::TargetObjectDomain::ExiledWithSource,
                    predicate,
                )
            } else {
                None
            }
        } else {
            let predicate = filter::lower_target_reading(lowering, scope, reads, &target.filter)?;
            if per_player(chooser)
                && matches!(&target.filter, ir::ObjectFilter::Not(excluded)
                    if matches!(excluded.as_ref(), ir::ObjectFilter::CardType(CardType::Land)))
                && target.players.is_none()
            {
                Some((
                    ValueType::Target,
                    crate::compiler_zone_move::nonland_permanent_predicate(),
                ))
            } else if graveyard || predicate.zone.is_some() || exiled_card(target) {
                card_predicate(target, predicate)
            } else if let Some(kinds) = ability_kinds(&target.kind)
                && target.players.is_none()
            {
                stack_object_matching(kinds, predicate)
            } else if spell_or_permanent(&target.kind) && target.players.is_none() {
                spell_or_permanent_matching(predicate)
            } else {
                target_predicate(&target.kind, target.players.as_ref(), predicate)
            }
        };
        Ok(lowered)
    });
    chooser = check_chooser(lowering, scope, target, position, chooser)?;
    let (minimum, maximum, count_binding) = count?;
    let lowered = match predicate? {
        None if tests_a_player(target) => {
            let set = target.players.as_ref();
            match set {
                Some(set) => Some((
                    ValueType::Player,
                    super::target_player::lower(lowering, scope, target, set)?,
                )),
                None => None,
            }
        }
        lowered => lowered,
    };
    let Some((value_type, predicate)) = lowered else {
        return Err(lowering.refuse(
            "TargetSpec",
            target,
            NodeCapability::Engine("target predicate"),
        ));
    };
    let permanent = matches!(&target.kind, ir::TargetKind::Object(domain)
            if domain.kind == ir::ObjectKind::Permanent && domain.zones == [ir::EventZone::Battlefield]);
    // A grouped singleton cannot be passed as a scalar parameter after an
    // optional group. Retain its identity for a consumer with legal-group IR.
    if let Some(super::bindings::CounterControl::Candidate(counters)) = scope.counter_control {
        if target_pair_slot(target, &predicate, count_binding, chooser, permanent)
            && scope.resolution == super::bindings::Resolution::Spell
            && position == 2
            && target.slot.0 != counters
            && (minimum, maximum) == (1, 1)
        {
            scope.counter_control = Some(super::bindings::CounterControl::Announced {
                counters,
                control: target.slot.0,
            });
            return Ok(TargetSpec {
                count_binding,
                minimum,
                maximum,
                predicate,
                distinct: true,
                chooser,
            });
        }
        scope.counter_control = None;
    }
    if scope.source_entry
        && position == 1
        && target.slot.0 == 0
        && target.chooser.is_none()
        && target.constraints.is_empty()
        && target.distribute.is_none()
        && (minimum, maximum) == (0, vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        && count_binding == TargetCountBinding::Fixed
        && predicate
            == (TargetSpecPredicate::SourceControllerZoneCardsWithAnySubtype {
                zone: crate::AbilityZone::Graveyard,
                subtypes: vec!["Aura".to_owned(), "Equipment".to_owned()],
            })
        && !scope.bindings.announces()
    {
        scope.attachment_return_group = Some(target.slot.0);
    } else if let Some(total) = &target.distribute {
        let distribution = lowering.field("distribute", |lowering| {
            division(lowering, scope, target, total, permanent)
        })?;
        if permanent {
            distribution.bind_group(scope, target.slot.0, maximum);
        }
        scope.bindings.division = Some(distribution);
    } else if (minimum, maximum) == (1, 1) && scope.bindings.division.is_some() {
        let (_, players) = legal_targets(scope, position, maximum);
        scope.bindings.player_group = Some((target.slot.0, players));
    } else if (minimum, maximum) == (1, 1) && !singleton_groups && !per_player(chooser) {
        let shape = (value_type, &predicate, permanent);
        announce_single_target(scope, target, position, minimum, shape);
    } else {
        // A body can read each member of a printed number of targets.
        if minimum == maximum
            && minimum > 1
            && target.chooser.is_none()
            && matches!(
                target.kind,
                ir::TargetKind::DamageRecipient | ir::TargetKind::Object { .. }
            )
        {
            scope
                .bindings
                .bind_fixed_group(target.slot.0, position, minimum);
        }
        let shape = Shape {
            position,
            minimum,
            maximum,
            count_binding,
            chooser,
            permanent,
        };
        target_groups::announce(lowering, scope, target, &shape, &predicate)?;
    }
    let predicate = relations::wrap(lowering, scope, target, predicate, maximum)?;
    let predicate = match exact {
        Some(relation) => relations::related(predicate, relation),
        None => predicate,
    };
    let predicate = if let Some(count) = limit {
        TargetSpecPredicate::UpToCount {
            count,
            inner: Box::new(predicate),
        }
    } else {
        predicate
    };
    Ok(TargetSpec {
        count_binding,
        minimum,
        maximum,
        predicate,
        distinct: true,
        chooser,
    })
}

/// A conjunction can refine a target without weakening its required type.
/// Keep the full predicate for validation; this fact only supplies consumers
/// which require a target known to be a particular permanent type.
fn single_required_type(predicate: &TargetSpecPredicate) -> Option<crate::PermanentType> {
    if let TargetSpecPredicate::PermanentTypes(types)
    | TargetSpecPredicate::PermanentEnteredThisTurn { types, .. }
    | TargetSpecPredicate::PermanentCharacteristics {
        required_types: types,
        ..
    } = predicate
        && let [kind] = types.as_slice()
    {
        return Some(*kind);
    }
    if let TargetSpecPredicate::ObjectMatching { predicate, .. } = predicate {
        return required_type_atom(predicate);
    }
    None
}

fn required_type_atom(predicate: &ObjectPredicate) -> Option<crate::PermanentType> {
    if let ObjectPredicate::CardTypes(mask) = predicate {
        return crate::PermanentType::ALL
            .into_iter()
            .find(|kind| kind.runtime_bit() == *mask);
    }
    if let ObjectPredicate::All(parts) = predicate {
        let mut kinds = parts.iter().filter_map(required_type_atom);
        let kind = kinds.next()?;
        return kinds.all(|other| other == kind).then_some(kind);
    }
    None
}

/// At announcement the host is the tap-cost input; at resolution the
/// deployed target predicate reads the locked paid object instead.
fn paid_attached_exclusion(scope: &Scope, target: &ir::TargetSpec) -> bool {
    let Some(super::payment_input::PaidObject::AttachedTap(component)) = scope.payment_input else {
        return false;
    };
    if target.players.is_some()
        || target.distribute.is_some()
        || !matches!(target.count, ir::Count::Exactly(ir::Expr::Constant(1)))
        || target.slot.0 != 0
        || !target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
    {
        return false;
    }
    matches!(creature_refinement(&target.filter), Some(ir::ObjectFilter::Not(excluded))
        if matches!(excluded.as_ref(), ir::ObjectFilter::SameObject(object)
            if matches!(super::payment_input::cost_object_input(object), Some(input)
                if matches!(input.payment, ir::PaymentRef::Activation)
                    && input.component == [component]
                    && matches!(input.view, ir::CostObjectView::Inputs)
                    && matches!(input.phase, ir::ObjectPhase::Before))))
}

/// A later permanent target can exclude an earlier singleton target. The
/// catalog's relational predicates retain that announced identity at both
/// announcement and resolution.
fn distinct_from_target(
    lowering: &mut Lowering,
    scope: &mut Scope,
    target: &ir::TargetSpec,
    position: u32,
) -> Option<TargetSpecPredicate> {
    if target.players.is_some()
        || !target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
    {
        return None;
    }
    let parts = if let ir::ObjectFilter::AllOf(parts) = &target.filter {
        parts.clone()
    } else {
        vec![target.filter.clone()]
    };
    let mut earlier = None;
    let mut remaining = Vec::new();
    for part in parts {
        if let ir::ObjectFilter::Not(inner) = &part
            && let ir::ObjectFilter::SameObject(ir::ObjectRef::Target { slot, index: 0 }) =
                inner.as_ref()
        {
            if earlier.is_some()
                || scope
                    .bindings
                    .announced_group(slot.0)
                    .is_none_or(|group| u32::from(group) >= position)
                || !scope
                    .bindings
                    .sole_target(slot.0)
                    .is_some_and(|target| target.permanent)
            {
                return None;
            }
            earlier = scope.bindings.announced_group(slot.0);
        } else {
            remaining.push(part);
        }
    }
    let target_group = earlier?;
    let rest = match remaining.as_slice() {
        [] => ir::ObjectFilter::Any,
        [one] => one.clone(),
        _ => ir::ObjectFilter::AllOf(remaining),
    };
    let filter = filter::lower_reading(
        lowering,
        scope,
        filter::Reads {
            zone: true,
            source: true,
            ..filter::Reads::default()
        },
        &rest,
    )
    .ok()?;
    let (_, predicate) = target_predicate(&target.kind, None, filter)?;
    if predicate == TargetSpecPredicate::Permanent {
        Some(TargetSpecPredicate::PermanentOtherThanTarget { target_group })
    } else if let TargetSpecPredicate::PermanentTypes(card_types) = predicate {
        Some(TargetSpecPredicate::PermanentTypesOtherThanTarget {
            target_group,
            card_types,
        })
    } else {
        None
    }
}

/// The objects of a target group that are still legal as the body begins
/// (rule 608.2b): an illegal target is not affected.
pub(super) fn group_objects(
    scope: &mut Scope,
    position: Option<u32>,
    maximum: u16,
) -> (Register, Register) {
    let targets = if let Some(position) = position {
        legal_targets(scope, position, maximum).1
    } else {
        // With a zero dynamic bound the engine can omit the group.
        // The frame guarantees this is the only target slot. Reading
        // all legal targets therefore includes the empty case.
        let ability = scope.ability();
        let targets = scope.emitter.register(ValueType::TargetSet);
        scope.emitter.require(Capability::CandidateSelection);
        scope.emitter.push(Operation::Select {
            out: targets,
            selector: SelectorKind::LegalTargets,
            inputs: vec![ability],
            maximum,
        });
        targets
    };
    let objects = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::Select {
        out: objects,
        selector: SelectorKind::ObjectsFromTargets,
        inputs: vec![targets],
        maximum,
    });
    (targets, objects)
}

pub(super) fn legal_targets(
    scope: &mut Scope,
    position: u32,
    maximum: u16,
) -> (Register, Register) {
    let ability = scope.ability();
    let group = scope.emitter.constant(i64::from(position));
    let targets = scope.emitter.register(ValueType::TargetSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out: targets,
        selector: SelectorKind::LegalTargetsInGroup,
        inputs: vec![ability, group],
        maximum,
    });
    (group, targets)
}

/// Rule 601.2d binds a share to each target at announcement. The
/// total, group id and ability travel together to the effect.
/// The target spec carries the announced bounds. The legal set may be
/// smaller at resolution (608.2b), even empty when X was chosen as zero.
fn lower_count(
    lowering: &mut Lowering,
    scope: &Scope,
    count: &ir::Count,
    count_x: bool,
) -> Lowered<(u16, u16, TargetCountBinding)> {
    use ir::{Count, Expr};
    use vizier_rules::MAXIMUM_BOUNDED_ITEMS as MAX;
    let bound = match count {
        Count::Exactly(Expr::AnnouncedX) if count_x => {
            return Ok((0, MAX, TargetCountBinding::ExactlyChosenX));
        }
        Count::UpTo(Expr::CountCounters {
            recipients,
            kind: Some(kind),
            information: ir::Information::CurrentOrLastKnown,
        }) if scope.resolution == super::bindings::Resolution::Activated
            && matches!(
                recipients.as_ref(),
                ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
            ) =>
        {
            let counter = super::vocabulary::counter_kind(lowering, kind)?;
            return Ok((0, MAX, TargetCountBinding::UpToSourceCounters(counter)));
        }
        Count::Exactly(Expr::Constant(n)) => Some((*n, *n)),
        Count::UpTo(Expr::Constant(n)) => Some((0, *n)),
        Count::Between {
            minimum: Expr::Constant(min),
            maximum: Expr::Constant(max),
        } => Some((*min, *max)),
        Count::AnyNumber => Some((0, i64::from(MAX))),
        // "One or more target creatures": no printed upper bound.
        Count::AtLeast(Expr::Constant(n)) => Some((*n, i64::from(MAX))),
        Count::Exactly(..)
        | Count::UpTo(..)
        | Count::AtLeast(..)
        | Count::AsManyAsCan(..)
        | Count::All
        | Count::PerPlayer { .. }
        | Count::Between { .. } => None,
    };
    bound
        .and_then(|(min, max)| Some((u16::try_from(min).ok()?, u16::try_from(max).ok()?)))
        .filter(|(min, max)| min <= max && (1..=MAX).contains(max))
        .map(|(min, max)| (min, max, TargetCountBinding::Fixed))
        .ok_or_else(|| {
            lowering.refuse(
                "Count",
                count,
                NodeCapability::Engine(super::target_count_gap::gap(count)),
            )
        })
}

/// A target that names a card in exile.
fn exiled_card(target: &ir::TargetSpec) -> bool {
    matches!(&target.kind, ir::TargetKind::Object(domain)
        if domain.kind == ir::ObjectKind::Card && domain.zones == [ir::EventZone::Exile])
}

/// Strip `ExiledWith(Source)` from an exile-card target filter so the target
/// uses `TargetObjectDomain::ExiledWithSource` (rule 607.2a). "A card exiled
/// with this" can also be written as a member of that set.
fn exiled_with_source_filter(target: &ir::TargetSpec) -> Option<ir::ObjectFilter> {
    if target.players.is_some() || !exiled_card(target) {
        return None;
    }
    let linked = |filter: &ir::ObjectFilter| {
        matches!(filter, ir::ObjectFilter::ExiledWith(ir::ObjectRef::Source))
            || matches!(filter, ir::ObjectFilter::InSet(set)
                if super::objects::cards_exiled_with_source(set))
    };
    if linked(&target.filter) {
        return Some(ir::ObjectFilter::Any);
    }
    let ir::ObjectFilter::AllOf(parts) = &target.filter else {
        return None;
    };
    let mut rest = parts
        .iter()
        .filter(|part| !linked(part))
        .cloned()
        .collect::<Vec<_>>();
    if rest.len() == parts.len() {
        return None;
    }
    Some(match rest.len() {
        0 => ir::ObjectFilter::Any,
        1 => rest.remove(0),
        _ => ir::ObjectFilter::AllOf(rest),
    })
}

/// A card that is face down in exile has no characteristics (rule 406.3),
/// and the engine's exile domain holds only face-up cards. So the predicate
/// must be one that no face-down card passes.
pub(super) fn face_down_card_fails(predicate: &ObjectPredicate) -> bool {
    if let ObjectPredicate::All(members) = predicate {
        return members.iter().any(face_down_card_fails);
    }
    if let ObjectPredicate::Any(members) = predicate {
        return !members.is_empty() && members.iter().all(face_down_card_fails);
    }
    if let ObjectPredicate::Not(inner) = predicate {
        return matches!(
            inner.as_ref(),
            ObjectPredicate::State(vizier_rules::ObjectStateFact::FaceDown)
        );
    }
    matches!(
        predicate,
        ObjectPredicate::CardTypes(_)
            | ObjectPredicate::Supertype(_)
            | ObjectPredicate::Subtype(_)
            | ObjectPredicate::Colors(_)
            | ObjectPredicate::Keyword(_)
            | ObjectPredicate::KeywordFamily(_)
            | ObjectPredicate::CardName(_)
            | ObjectPredicate::CountsAsNamed(_)
            | ObjectPredicate::State(
                vizier_rules::ObjectStateFact::Suspended
                    // The Adventure is on the face of the card (rule 715.1).
                    | vizier_rules::ObjectStateFact::HasAdventure
            )
    )
}

/// The catalog predicate of a target card in a graveyard (rule 115.1:
/// a target is an object in a zone, and a card in a graveyard is one).
/// "Target creature card in your graveyard" is a card of those types in the
/// controller's graveyard; "in a graveyard" is any player's. Other
/// conditions, including intersections of card types, use the shared
/// object predicate within the same graveyard domain.
fn card_predicate(
    target: &ir::TargetSpec,
    filter: Filter,
) -> Option<(ValueType, TargetSpecPredicate)> {
    if exiled_card(target) {
        let known = filter.predicate.as_ref().is_some_and(face_down_card_fails);
        return (target.players.is_none()
            && matches!(filter.zone, None | Some(CardZone::Exile))
            && known)
            .then(|| matching(vizier_content_magic::TargetObjectDomain::Exile, filter))
            .flatten();
    }
    let zone = filter.zone.unwrap_or(CardZone::AnyGraveyard);
    let ir::TargetKind::Object(domain) = &target.kind else {
        return None;
    };
    if target.players.is_some()
        || !matches!(domain.kind, ir::ObjectKind::Card | ir::ObjectKind::Any)
        || domain.zones != [ir::EventZone::Graveyard]
    {
        return None;
    }
    let Some(types) = card_types(&target.filter).filter(|_| filter.inputs.is_empty()) else {
        let domain = match zone {
            CardZone::AnyGraveyard => vizier_content_magic::TargetObjectDomain::Graveyard,
            CardZone::YourGraveyard => {
                vizier_content_magic::TargetObjectDomain::ControllerGraveyard
            }
            CardZone::Exile => return None,
        };
        return matching(domain, filter);
    };
    let permanent_types = types
        .iter()
        .map(|card_type| super::vocabulary::permanent_type(card_type))
        .collect::<Option<Vec<_>>>();
    let predicate = match (zone, permanent_types) {
        (CardZone::YourGraveyard, Some(card_types)) => {
            TargetSpecPredicate::SourceControllerZoneCards {
                zone: crate::AbilityZone::Graveyard,
                card_types,
            }
        }
        (CardZone::YourGraveyard, _) => TargetSpecPredicate::SourceControllerZoneCardTypes {
            zone: crate::AbilityZone::Graveyard,
            card_types: types
                .iter()
                .map(|card_type| super::vocabulary::zone_card_type_name(card_type))
                .collect::<Option<_>>()?,
        },
        (CardZone::AnyGraveyard, Some(card_types)) => TargetSpecPredicate::ZoneCards {
            zone: crate::AbilityZone::Graveyard,
            card_types,
            required_supertypes: Vec::new(),
            required_subtypes: Vec::new(),
        },
        (CardZone::AnyGraveyard, None) => {
            return matching(vizier_content_magic::TargetObjectDomain::Graveyard, filter);
        }
        (CardZone::Exile, _) => return None,
    };
    Some((ValueType::Target, predicate))
}

/// The card types a graveyard card filter names, in printed order: none,
/// one, or alternatives. Any other condition is not read.
fn card_types(filter: &ir::ObjectFilter) -> Option<Vec<&CardType>> {
    if matches!(filter, ir::ObjectFilter::InZone(..) | ir::ObjectFilter::Any) {
        return Some(Vec::new());
    }
    if let ir::ObjectFilter::CardType(card_type) = filter {
        return Some(vec![card_type]);
    }
    if let ir::ObjectFilter::AnyOf(alternatives) = filter {
        let types = alternatives
            .iter()
            .map(|alternative| {
                if let ir::ObjectFilter::CardType(card_type) = alternative {
                    Some(card_type)
                } else {
                    None
                }
            })
            .collect::<Option<Vec<_>>>()?;
        return (!types.is_empty()).then_some(types);
    }
    if let ir::ObjectFilter::AllOf(members) = filter {
        let mut types = Vec::new();
        for member in members {
            let next = card_types(member)?;
            // The zone-card predicate tests membership in a union. It
            // cannot express a card that must have two types at once.
            if !types.is_empty() && !next.is_empty() {
                return None;
            }
            types.extend(next);
        }
        return Some(types);
    }
    None
}

/// The catalog predicate for a target. A predicate the catalog's fixed
/// forms express keeps that form; another permanent predicate is the
/// engine's object predicate, whose inputs the announcing frame supplies.
fn target_predicate(
    kind: &ir::TargetKind,
    players: Option<&ir::PlayerSet>,
    filter: Filter,
) -> Option<(ValueType, TargetSpecPredicate)> {
    let fixed = if filter.inputs.is_empty() {
        fixed_predicate(kind, players, filter.predicate.as_ref())
    } else {
        None
    };
    if fixed.is_some() {
        return fixed;
    }
    if *kind == ir::TargetKind::DamageRecipient {
        return damage_recipient(players, filter);
    }
    let ir::TargetKind::Object(domain) = kind else {
        return None;
    };
    if players.is_some() {
        return None;
    }
    if domain.kind == ir::ObjectKind::Permanent && domain.zones == [ir::EventZone::Battlefield] {
        return matching(vizier_content_magic::TargetObjectDomain::Permanent, filter);
    }
    if domain.kind == ir::ObjectKind::Spell
        && domain.zones == [ir::EventZone::Stack]
        && filter.predicate.as_ref().is_some_and(|predicate| {
            !filter::reads_adventure(predicate) && filter::spell_quality(predicate)
        })
    {
        return matching(vizier_content_magic::TargetObjectDomain::Spell, filter);
    }
    None
}

/// "Any target" with a condition on the objects (rule 115.4): a player, or a
/// creature, planeswalker or battle that satisfies the predicate. A named
/// set of players limits the player alternative only. Without one, only
/// exclusions keep every player.
fn damage_recipient(
    players: Option<&ir::PlayerSet>,
    filter: Filter,
) -> Option<(ValueType, TargetSpecPredicate)> {
    fn excludes_only(predicate: &ObjectPredicate) -> bool {
        if let ObjectPredicate::Not(_) = predicate {
            true
        } else if let ObjectPredicate::All(members) = predicate {
            members.iter().all(excludes_only)
        } else {
            false
        }
    }
    let domain = match players {
        None if filter.predicate.as_ref().is_some_and(excludes_only) => {
            vizier_content_magic::TargetObjectDomain::PermanentOrPlayer
        }
        Some(ir::PlayerSet::All) => vizier_content_magic::TargetObjectDomain::PermanentOrPlayer,
        Some(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)) => {
            vizier_content_magic::TargetObjectDomain::PermanentOrOpponent
        }
        _ => return None,
    };
    matching(domain, filter)
}

/// A target or trigger predicate reads only inputs its frame supplies.
pub(super) fn matching(
    domain: vizier_content_magic::TargetObjectDomain,
    filter: Filter,
) -> Option<(ValueType, TargetSpecPredicate)> {
    let predicate = filter.predicate?;
    let inputs = target_inputs(filter.inputs)?;
    Some((
        ValueType::Target,
        TargetSpecPredicate::ObjectMatching {
            domain,
            predicate,
            inputs,
        },
    ))
}

/// The inputs of a filter as a target reads them.
pub(super) fn target_inputs(inputs: Vec<Input>) -> Option<Vec<TargetSpecPredicateInput>> {
    inputs
        .into_iter()
        .map(|input| match input {
            Input::Source => Some(TargetSpecPredicateInput::Source),
            Input::Controller => Some(TargetSpecPredicateInput::Controller),
            Input::Subtype(subtype) => Some(TargetSpecPredicateInput::Subtype(subtype)),
            // A target is chosen before the body computes a register.
            Input::Register(_) => None,
            Input::ChosenX => Some(TargetSpecPredicateInput::ChosenX),
            Input::Counted(value) => Some(TargetSpecPredicateInput::Counted(value)),
            Input::EventPlayer => Some(TargetSpecPredicateInput::EventPlayer),
            Input::DefendingPlayer => Some(TargetSpecPredicateInput::DefendingPlayer),
            Input::ActivePlayer => Some(TargetSpecPredicateInput::ActivePlayer),
            Input::EventObject(number) => Some(TargetSpecPredicateInput::EventObject(number)),
            Input::ControllerGraveyardSize => {
                Some(TargetSpecPredicateInput::ControllerGraveyardSize)
            }
            Input::SourceSuccessor => Some(TargetSpecPredicateInput::SourceSuccessor),
            Input::EventAmount => Some(TargetSpecPredicateInput::EventAmount),
            Input::EventSuccessor => Some(TargetSpecPredicateInput::EventSuccessor),
        })
        .gather::<Option<_>>()
}

/// The catalog's fixed forms, which read no inputs.
fn fixed_predicate(
    kind: &ir::TargetKind,
    players: Option<&ir::PlayerSet>,
    predicate: Option<&ObjectPredicate>,
) -> Option<(ValueType, TargetSpecPredicate)> {
    match (kind, players, predicate) {
        (ir::TargetKind::Player, Some(ir::PlayerSet::All), None) => {
            Some((ValueType::Player, TargetSpecPredicate::Player))
        }
        (ir::TargetKind::Player, Some(players), None)
            if super::players::attacked_this_turn(players) =>
        {
            Some((
                ValueType::Player,
                TargetSpecPredicate::PlayerAttackedThisTurn,
            ))
        }
        // Rule 102.2. A target opponent excludes the ability's controller.
        (
            ir::TargetKind::Player,
            Some(ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)),
            None,
        ) => Some((ValueType::Player, TargetSpecPredicate::OpponentPlayer)),
        // Only the player alternative is restricted by "opponent". The
        // planeswalker may have any controller (rule 115.4).
        (
            ir::TargetKind::DamageRecipient,
            Some(players),
            Some(ObjectPredicate::CardTypes(types)),
        ) if *types == crate::PermanentType::Planeswalker.runtime_bit() => {
            let predicate = if matches!(players, ir::PlayerSet::All) {
                TargetSpecPredicate::PlayerOrPlaneswalker
            } else if matches!(
                players,
                ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
            ) {
                TargetSpecPredicate::OpponentPlayerOrPlaneswalker
            } else {
                return None;
            };
            Some((ValueType::Target, predicate))
        }
        (ir::TargetKind::DamageRecipient, None | Some(ir::PlayerSet::All), None) => {
            Some((ValueType::Target, TargetSpecPredicate::Any))
        }
        (ir::TargetKind::Object(domain), None, predicate) => {
            object_predicate(domain, predicate).map(|predicate| (ValueType::Target, predicate))
        }
        (
            ir::TargetKind::Player | ir::TargetKind::DamageRecipient | ir::TargetKind::Object(_),
            ..,
        ) => None,
    }
}

/// A permanent, a permanent of some types, or a spell.
fn object_predicate(
    domain: &ir::ObjectDomain,
    predicate: Option<&ObjectPredicate>,
) -> Option<TargetSpecPredicate> {
    let battlefield = domain.zones == [ir::EventZone::Battlefield];
    let stack = domain.zones == [ir::EventZone::Stack];
    match (&domain.kind, predicate) {
        (ir::ObjectKind::Permanent, None) if battlefield => Some(TargetSpecPredicate::Permanent),
        // The catalog's permanent types have no battle.
        (ir::ObjectKind::Permanent, Some(ObjectPredicate::CardTypes(mask)))
            if battlefield && mask & !permanent_bits() == 0 =>
        {
            Some(TargetSpecPredicate::PermanentTypes(
                crate::PermanentType::ALL
                    .into_iter()
                    .filter(|permanent_type| mask & permanent_type.runtime_bit() != 0)
                    .gather(),
            ))
        }
        (ir::ObjectKind::Spell, None) if stack => Some(TargetSpecPredicate::Spell),
        (ir::ObjectKind::Spell, Some(predicate)) if stack => spell_predicate(predicate),
        (
            ir::ObjectKind::Permanent
            | ir::ObjectKind::Spell
            | ir::ObjectKind::Any
            | ir::ObjectKind::Card
            | ir::ObjectKind::Ability,
            _,
        ) => None,
    }
}

/// The runtime bits of the five permanent types.
fn permanent_bits() -> u8 {
    crate::PermanentType::ALL
        .into_iter()
        .fold(0, |bits, permanent_type| {
            bits | permanent_type.runtime_bit()
        })
}

/// Stack objects retain their card types and colors (rules 112.1 and
/// 202.2). The catalog spells out the alternatives of a type union.
fn spell_predicate(predicate: &ObjectPredicate) -> Option<TargetSpecPredicate> {
    use vizier_content_magic::RegionCardType;
    if let ObjectPredicate::Colors(mask) = predicate {
        return crate::ManaColor::from_runtime_bit(*mask).map(TargetSpecPredicate::spell_color);
    }
    if let ObjectPredicate::Not(positive) = predicate {
        return (positive.as_ref()
            == &ObjectPredicate::CardTypes(crate::PermanentType::Creature.runtime_bit()))
            .then_some(TargetSpecPredicate::SpellNoncreature);
    }
    let ObjectPredicate::CardTypes(mask) = predicate else {
        return None;
    };
    if let Some(permanent) = crate::PermanentType::ALL
        .into_iter()
        .find(|kind| kind.runtime_bit() == *mask)
    {
        return Some(TargetSpecPredicate::SpellType(permanent));
    }
    let mut types = RegionCardType::ALL
        .into_iter()
        .filter(|kind| kind.runtime_bit() & mask != 0)
        .map(|kind| kind.oracle_name().to_owned())
        .gather::<Vec<_>>();
    types.sort_unstable();
    (!types.is_empty()).then_some(TargetSpecPredicate::SpellCardTypes(types))
}

/// Rule 509 allows either direction of this relation. A restriction
/// naming just one direction must keep its narrower predicate.
pub(crate) fn combat_opponent(target: &ir::TargetSpec) -> Option<TargetSpecPredicate> {
    use ir::ObjectFilter::{AllOf, AnyOf, BlockedByObject, BlockingObject, CardType as Type};
    use ir::ObjectRef::Source;
    use oracle_ir_grammar::model::mtg_types::CardType;
    let ir::TargetKind::Object(domain) = &target.kind else {
        return None;
    };
    if target.players.is_some()
        || target.distribute.is_some()
        || domain.kind != ir::ObjectKind::Permanent
        || domain.zones != [ir::EventZone::Battlefield]
    {
        return None;
    }
    let AllOf(filters) = &target.filter else {
        return None;
    };
    let ([Type(CardType::Creature), AnyOf(relations)]
    | [AnyOf(relations), Type(CardType::Creature)]) = filters.as_slice()
    else {
        return None;
    };
    matches!(
        relations.as_slice(),
        [BlockedByObject(Source), BlockingObject(Source)]
            | [BlockingObject(Source), BlockedByObject(Source)]
    )
    .then_some(TargetSpecPredicate::CreatureBlockingOrBlockedBySource)
}

/// These restrictions apply when announcing the target and when checking
/// it again on resolution, separately from the duration of any control.
pub(crate) fn relative_creature(filter: &ir::ObjectFilter) -> Option<TargetSpecPredicate> {
    use crate::compiler_clause_parts::creature_characteristics;
    use crate::{
        TargetSpecCharacteristic, TargetSpecCharacteristicComparison, TargetSpecComparison,
        TargetSpecControllerRelation,
    };
    if let ir::ObjectFilter::AllOf(parts) = filter
        && parts.len() == 3
        && parts
            .iter()
            .any(|part| matches!(part, ir::ObjectFilter::CardType(CardType::Creature)))
        && parts.iter().any(|part| {
            matches!(
                part,
                ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                    ir::PlayerRef::AbilityController
                ))
            )
        })
        && parts.iter().any(|part| {
            matches!(
                part,
                ir::ObjectFilter::Property {
                    property: ir::Property::Toughness,
                    test: ir::NumberTest::Compare {
                        comparison: ir::Comparison::Less,
                        value: ir::Expr::ObjectProperty {
                            object: ir::ObjectRef::Source,
                            property: ir::Property::Power,
                            information: ir::Information::CurrentOrLastKnown,
                        },
                    },
                }
            )
        })
    {
        let mut predicate =
            creature_characteristics(Vec::new(), TargetSpecControllerRelation::SourceController);
        if let TargetSpecPredicate::PermanentCharacteristics { comparisons, .. } = &mut predicate {
            comparisons.push(TargetSpecCharacteristicComparison {
                target: TargetSpecCharacteristic::Toughness,
                comparison: TargetSpecComparison::LessThan,
                source: TargetSpecCharacteristic::Power,
            });
        }
        return Some(predicate);
    }
    let refinement = creature_refinement(filter)?;
    if let Some(land) = controller_land(refinement) {
        return Some(creature_characteristics(
            Vec::new(),
            TargetSpecControllerRelation::ControllerControlsBasicLand(land),
        ));
    }
    if !super::duration::power_at_most_source_power(refinement) {
        return None;
    }
    let mut predicate = creature_characteristics(Vec::new(), TargetSpecControllerRelation::Any);
    if let TargetSpecPredicate::PermanentCharacteristics { comparisons, .. } = &mut predicate {
        comparisons.push(TargetSpecCharacteristicComparison {
            target: TargetSpecCharacteristic::Power,
            comparison: TargetSpecComparison::LessThanOrEqual,
            source: TargetSpecCharacteristic::Power,
        });
    }
    Some(predicate)
}

pub(crate) fn creature_refinement(filter: &ir::ObjectFilter) -> Option<&ir::ObjectFilter> {
    use ir::ObjectFilter::{AllOf, CardType as Type};
    let AllOf(parts) = filter else { return None };
    match parts.as_slice() {
        [Type(CardType::Creature), refinement] | [refinement, Type(CardType::Creature)] => {
            Some(refinement)
        }
        _ => None,
    }
}

fn controller_land(filter: &ir::ObjectFilter) -> Option<crate::BasicLandType> {
    let ir::ObjectFilter::ControlledBy(ir::PlayerSet::Matching { binding, condition }) = filter
    else {
        return None;
    };
    let Some((ir::PlayerRef::Bound(controller), ir::ObjectFilter::Subtype(subtype), 1)) =
        super::values::control_count(condition.as_ref())
    else {
        return None;
    };
    if binding.0 != controller.0 {
        return None;
    }
    crate::compiler_clause_parts::basic_land_subtype(super::vocabulary::basic_land_type_name(
        subtype,
    )?)
}

/// The enchanting Aura cannot itself witness "another Aura" after
/// it enters the battlefield (rule 303.4).
fn another_aura(filter: &ir::ObjectFilter) -> bool {
    use ir::ObjectFilter::{AllOf, HasAttached, Not, SameObject, Subtype};
    use oracle_ir_grammar::model::mtg_types::SubType::Aura;
    let Some(HasAttached(attached)) = creature_refinement(filter) else {
        return false;
    };
    let AllOf(parts) = attached.as_ref() else {
        return false;
    };
    matches!(parts.as_slice(),[Subtype(Aura),Not(other)]|[Not(other),Subtype(Aura)]
        if matches!(other.as_ref(),SameObject(ir::ObjectRef::Source)))
}

pub(crate) fn single_target(announcement: &ir::Announcement) -> Option<&ir::TargetSpec> {
    let [target] = announcement.targets.as_slice() else {
        return None;
    };
    (announcement.modes.is_none()
        && target.slot.0 == 0
        && target.distribute.is_none()
        && target.constraints.is_empty()
        && target.chooser.is_none()
        && target.players.is_none()
        && matches!(target.count, ir::Count::Exactly(ir::Expr::Constant(1))))
    .then_some(target)
}

pub(crate) fn target_domain(
    target: &ir::TargetSpec,
    kind: &ir::ObjectKind,
    zone: ir::EventZone,
) -> bool {
    matches!(&target.kind,ir::TargetKind::Object(domain) if &domain.kind==kind && domain.zones==[zone])
}

pub(crate) fn first_target(objects: &ir::ObjectSet) -> bool {
    matches!(objects,ir::ObjectSet::One(object) if first_local_target(object))
}

pub(crate) fn first_local_target(object: &ir::ObjectRef) -> bool {
    matches!(
        object,
        ir::ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        }
    )
}

pub(crate) fn active_player_nonwall(filter: &ir::ObjectFilter) -> bool {
    use ir::{ObjectFilter as Filter, ObjectState, PlayerRef, PlayerSet};
    use oracle_ir_grammar::model::mtg_types::SubType;
    matches!(filter, Filter::AllOf(filters) if filters.len() == 4
        && filters.iter().any(|f| matches!(f, Filter::CardType(CardType::Creature)))
        && filters.iter().any(|f| matches!(f, Filter::State(ObjectState::ControlledSinceTurnBegan)))
        && filters.iter().any(|f| matches!(f, Filter::ControlledBy(PlayerSet::One(PlayerRef::Active))))
        && filters.iter().any(|f| matches!(f, Filter::Not(excluded)
            if matches!(excluded.as_ref(), Filter::Subtype(SubType::Wall)))))
}

#[test]
fn candidate_graveyard_size_requires_the_unfiltered_controller_zone() {
    use vizier_content_magic::TargetObjectDomain;
    use vizier_rules::{IntegerComparison, ObjectNumber};

    let mut value = serde_json::json!({
        "modes":null, "targets":[{
            "chooser":null, "constraints":[], "count":{"Exactly":{"kind":"Constant","args":1}},
            "distribute":null, "filter":{"kind":"Property","args":{
                "property":"ManaValue","test":{"kind":"Compare","args":{
                    "comparison":"LessOrEqual","value":{"kind":"CountObjects","args":{
                        "kind":"Zone","args":{"kind":"Card","filter":{"kind":"Any"},
                        "scope":{"Players":{"zone":"Graveyard","players":{"kind":"One",
                        "args":{"kind":"ControllerOf","args":{"kind":"Candidate"}}}}}}
                    }}
                }}
            }},
            "kind":{"Object":{"kind":"Spell","zones":["Stack"]}}, "players":null, "slot":0
        }]
    });
    let lower = |value: &serde_json::Value| {
        let announcement: ir::Announcement = serde_json::from_value(value.clone()).unwrap();
        lower_announcement(
            &mut Lowering::default(),
            &mut Scope::default(),
            &announcement,
            false,
        )
    };
    for domain in [TargetObjectDomain::Spell, TargetObjectDomain::Permanent] {
        if domain == TargetObjectDomain::Permanent {
            value["targets"][0]["kind"]["Object"] =
                serde_json::json!({"kind":"Permanent","zones":["Battlefield"]});
        }
        assert_eq!(
            lower(&value).unwrap()[0].predicate,
            TargetSpecPredicate::ObjectMatching {
                domain,
                predicate: ObjectPredicate::CompareInput {
                    number: ObjectNumber::ManaValue,
                    comparison: IntegerComparison::LessThanOrEqual,
                    input: 0,
                },
                inputs: vec![TargetSpecPredicateInput::ControllerGraveyardSize],
            }
        );
    }
    let zone = "/targets/0/filter/args/test/args/value/args/args";
    for (path, changed) in [
        ("/scope/Players/zone", serde_json::json!("Hand")),
        (
            "/filter",
            serde_json::json!({"kind":"CardType","args":"Creature"}),
        ),
        (
            "/scope/Players/players/args/kind",
            serde_json::json!("OwnerOf"),
        ),
    ] {
        let mut wrong = value.clone();
        *wrong.pointer_mut(&format!("{zone}{path}")).unwrap() = changed;
        assert!(lower(&wrong).is_err());
    }
}

#[test]
fn spell_target_binds_only_the_requested_cast_ordinal() {
    use ir::{CastScope, Expr, ObjectFilter as F};
    use vizier_rules::{IntegerComparison, ObjectNumber};

    let mut announcement: ir::Announcement = serde_json::from_value(serde_json::json!({
        "modes":null, "targets":[{
            "chooser":null, "constraints":[], "count":{"Exactly":{"kind":"Constant","args":1}},
            "distribute":null, "filter":{"kind":"Any"},
            "kind":{"Object":{"kind":"Spell","zones":["Stack"]}}, "players":null, "slot":0
        }]
    }))
    .unwrap();
    let nth = |ordinal, spells, by, scope| F::NthCast {
        ordinal: Expr::Constant(ordinal),
        spells: Box::new(spells),
        by,
        scope,
    };
    let lower = |announcement: &ir::Announcement, scope: &mut Scope| {
        lower_announcement(&mut Lowering::default(), scope, announcement, false)
    };
    for place in [1, 2, 17] {
        announcement.targets[0].filter = nth(place, F::Any, None, CastScope::Turn);
        let mut scope = Scope::default();
        let targets = lower(&announcement, &mut scope).unwrap();
        assert_eq!(
            targets[0].predicate,
            TargetSpecPredicate::ObjectMatching {
                domain: vizier_content_magic::TargetObjectDomain::Spell,
                predicate: ObjectPredicate::Compare {
                    number: ObjectNumber::CastPositionThisTurn,
                    comparison: IntegerComparison::Equal,
                    value: place,
                },
                inputs: vec![],
            }
        );
        let bound = scope.bindings.target(0, 0).unwrap();
        assert!(scope.bindings.spell_targets.contains(&bound.register));
        assert!(scope.bindings.stack_targets.contains(&bound.register));
        assert!(scope.bindings.target(0, 1).is_none());
    }
    for refused in [
        nth(0, F::Any, None, CastScope::Turn),
        nth(2, F::Any, None, CastScope::Game),
        nth(2, F::CardType(CardType::Creature), None, CastScope::Turn),
        nth(
            2,
            F::Any,
            Some(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
            CastScope::Turn,
        ),
    ] {
        announcement.targets[0].filter = refused;
        assert!(lower(&announcement, &mut Scope::default()).is_err());
    }
    announcement.targets[0].filter = nth(2, F::Any, None, CastScope::Turn);
    announcement.targets[0].kind = ir::TargetKind::Object(ir::ObjectDomain {
        kind: ir::ObjectKind::Permanent,
        zones: vec![ir::EventZone::Battlefield],
    });
    assert!(lower(&announcement, &mut Scope::default()).is_err());
}

#[test]
fn active_player_continuous_creature_target_preserves_every_operand() {
    let mut value = serde_json::json!({"modes":null,"targets":[{
        "chooser":null,"constraints":[],"count":{"Exactly":{"kind":"Constant","args":1}},
        "distribute":null,"filter":{"kind":"AllOf","args":[
            {"kind":"State","args":"ControlledSinceTurnBegan"},
            {"kind":"CardType","args":"Creature"},
            {"kind":"Not","args":{"kind":"Subtype","args":"Wall"}},
            {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"Active"}}}
        ]},"kind":{"Object":{"kind":"Permanent","zones":["Battlefield"]}},
        "players":null,"slot":0
    }]});
    let parse = |value: &serde_json::Value| {
        serde_json::from_value::<ir::Announcement>(value.clone()).unwrap()
    };
    let mut scope = Scope::default();
    let targets =
        lower_announcement(&mut Lowering::default(), &mut scope, &parse(&value), false).unwrap();
    assert_eq!(
        targets[0].predicate,
        TargetSpecPredicate::ActivePlayerContinuousCreatureWithoutSubtype("Wall".to_owned())
    );
    assert!(scope.bindings.single_permanent_target());
    value["targets"][0]["filter"]["args"][3]["args"]["args"]["kind"] =
        serde_json::json!("AbilityController");
    let target = &parse(&value).targets[0];
    assert!(!active_player_nonwall(&target.filter));
    assert!(special_target(&mut Lowering::default(), &mut Scope::default(), target, 1).is_none());
}

/// A creature predicate excluding the source Aura's current or last known host.
pub(super) fn creature_other_than_attached(filter: &ir::ObjectFilter) -> bool {
    use oracle_ir_grammar::model::mtg_types::CardType;
    let ir::ObjectFilter::AllOf(parts) = filter else {
        return false;
    };
    parts.len() == 2
        && parts
            .iter()
            .any(|part| matches!(part, ir::ObjectFilter::CardType(CardType::Creature)))
        && parts.iter().any(|part| {
            matches!(part, ir::ObjectFilter::Not(inner)
            if matches!(inner.as_ref(), ir::ObjectFilter::SameObject(
                ir::ObjectRef::AttachedToCurrentOrLastKnown(source))
                if matches!(source.as_ref(), ir::ObjectRef::Source)))
        })
}

#[cfg(test)]
#[test]
fn source_defender_target_reads_the_observed_or_the_current_defender() {
    let announcement: ir::Announcement = serde_json::from_value(serde_json::json!({
        "modes":null, "targets":[{
            "chooser":null,"constraints":[],"count":{"Exactly":{"kind":"Constant","args":1}},
            "distribute":null,"filter":{"kind":"AllOf","args":[
                {"kind":"CardType","args":"Creature"},
                {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"DefendingPlayerOf","args":{"kind":"Source"}}}}
            ]},"kind":{"Object":{"kind":"Permanent","zones":["Battlefield"]}},"players":null,"slot":0
        }]
    })).unwrap();
    let mut scope = Scope {
        resolution: super::bindings::Resolution::Triggered,
        event_player: super::bindings::EventPlayer::Defender(None),
        ..Scope::default()
    };
    let targets =
        lower_announcement(&mut Lowering::default(), &mut scope, &announcement, false).unwrap();
    assert_eq!(
        targets[0].predicate,
        TargetSpecPredicate::DefendingPlayerCreature
    );
    assert!(scope.bindings.target(0, 0).is_some());
    // Without an observed attack the predicate names the defending player.
    let mut no_observation = Scope {
        resolution: super::bindings::Resolution::Triggered,
        ..Scope::default()
    };
    let targets = lower_announcement(
        &mut Lowering::default(),
        &mut no_observation,
        &announcement,
        false,
    )
    .unwrap();
    assert!(
        matches!(&targets[0].predicate, TargetSpecPredicate::ObjectMatching { inputs, .. }
            if inputs.contains(&crate::TargetSpecPredicateInput::DefendingPlayer)),
        "{targets:?}"
    );
}

#[test]
fn defending_permanent_target_requires_source_defender() {
    let mut announcement: serde_json::Value = serde_json::json!({
        "modes":null, "targets":[{
            "chooser":null,"constraints":[],"count":{"Exactly":{"kind":"Constant","args":1}},
            "distribute":null,"filter":{"kind":"AllOf","args":[
                {"kind":"CardType","args":"Land"},
                {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"DefendingPlayerOf","args":{"kind":"Source"}}}}
            ]},"kind":{"Object":{"kind":"Permanent","zones":["Battlefield"]}},"players":null,"slot":0
        }]
    });
    let target: ir::Announcement = serde_json::from_value(announcement.clone()).unwrap();
    let mut scope = Scope {
        resolution: super::bindings::Resolution::Triggered,
        event_player: super::bindings::EventPlayer::Defender(None),
        ..Scope::default()
    };
    let result = lower_announcement(&mut Lowering::default(), &mut scope, &target, false).unwrap();
    assert_eq!(
        result[0].predicate,
        TargetSpecPredicate::DefendingPlayerPermanentTypes(vec![crate::PermanentType::Land])
    );
    announcement["targets"][0]["filter"]["args"][1]["args"]["args"]["args"]["kind"] =
        "EventSubject".into();
    let changed: ir::Announcement = serde_json::from_value(announcement).unwrap();
    let mut scope = Scope {
        resolution: super::bindings::Resolution::Triggered,
        event_player: super::bindings::EventPlayer::Defender(None),
        ..Scope::default()
    };
    // The attack of the creature of the event has a defender of its own.
    let result = lower_announcement(&mut Lowering::default(), &mut scope, &changed, false).unwrap();
    assert!(
        matches!(&result[0].predicate, TargetSpecPredicate::ObjectMatching { inputs, .. }
            if inputs.contains(&crate::TargetSpecPredicateInput::EventPlayer)),
        "{result:?}"
    );
    // Another event has no defender.
    let mut scope = Scope {
        resolution: super::bindings::Resolution::Triggered,
        ..Scope::default()
    };
    assert!(lower_announcement(&mut Lowering::default(), &mut scope, &changed, false).is_err());
}

#[cfg(test)]
mod mutate_target_tests {
    use super::*;

    #[test]
    fn mutate_graveyard_target_preserves_every_qualification() {
        let target = serde_json::json!({
            "chooser":null, "constraints":[], "count":{"Exactly":{"kind":"Constant","args":1}},
            "distribute":null, "filter":{"kind":"AllOf","args":[
                {"kind":"CardType","args":"Creature"},
                {"kind":"HasKeywordFamily","args":"Mutate"},
                {"kind":"InZone","args":{"Players":{"zone":"Graveyard","players":{"kind":"One","args":{"kind":"AbilityController"}}}}}
            ]}, "kind":{"Object":{"kind":"Card","zones":["Graveyard"]}}, "players":null, "slot":0
        });
        let parse = |value| serde_json::from_value::<ir::TargetSpec>(value).unwrap();
        assert_eq!(
            qualified_target(&parse(target.clone()), false),
            Some(TargetSpecPredicate::SourceControllerGraveyardCreatureWithMutate)
        );
        let mut wrong = target.clone();
        wrong["filter"]["args"][1]["args"] = "Rampage".into();
        assert_eq!(qualified_target(&parse(wrong), false), None);
        let mut wrong = target;
        wrong["filter"]["args"][2]["args"]["Players"]["zone"] = "Exile".into();
        assert_eq!(qualified_target(&parse(wrong), false), None);
    }
}

#[cfg(test)]
mod paid_attachment_tests {
    use super::*;

    #[test]
    fn paid_attachment_exclusion_checks_cost_component_and_phase() {
        let target = serde_json::json!({
            "chooser":null,"constraints":[],"count":{"Exactly":{"kind":"Constant","args":1}},"distribute":null,
            "filter":{"kind":"AllOf","args":[{"kind":"CardType","args":"Creature"},
                {"kind":"Not","args":{"kind":"SameObject","args":{"kind":"Query","args":{
                    "index":0,"objects":{"kind":"CostObjects","args":{"payment":"Activation","component":[0],"view":"Inputs","phase":"Before"}}
                }}}}]},
            "kind":{"Object":{"kind":"Permanent","zones":["Battlefield"]}},"players":null,"slot":0
        });
        let parse = |value| serde_json::from_value::<ir::TargetSpec>(value).unwrap();
        let scope = Scope {
            payment_input: Some(super::super::payment_input::PaidObject::AttachedTap(0)),
            ..Scope::default()
        };
        assert!(paid_attached_exclusion(&scope, &parse(target.clone())));
        let mut wrong = target.clone();
        wrong["filter"]["args"][1]["args"]["args"]["args"]["objects"]["args"]["component"] =
            serde_json::json!([1]);
        assert!(!paid_attached_exclusion(&scope, &parse(wrong)));
        let mut wrong = target;
        wrong["filter"]["args"][1]["args"]["args"]["args"]["objects"]["args"]["phase"] =
            "After".into();
        assert!(!paid_attached_exclusion(&scope, &parse(wrong)));
        assert!(!paid_attached_exclusion(
            &Scope::default(),
            &parse(serde_json::json!({
                "chooser":null,"constraints":[],"count":{"Exactly":{"kind":"Constant","args":1}},"distribute":null,
                "filter":{"kind":"CardType","args":"Creature"},
                "kind":{"Object":{"kind":"Permanent","zones":["Battlefield"]}},"players":null,"slot":0
            }))
        ));
    }

    #[test]
    fn paid_attachment_exclusion_compiles_and_admits_veterans_voice() {
        use super::super::CompilePath;
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"68d25ba4-d710-4090-bceb-5cfbd6bb63a1", "name":"Veteran's Voice",
            "layout":"normal", "mana_cost":"{R}", "type_line":"Enchantment — Aura", "keywords":["Enchant"],
            "oracle_text":"Enchant creature you control\nTap enchanted creature: Target creature other than the creature tapped this way gets +2/+1 until end of turn. Activate only if enchanted creature is untapped."
        })).unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = crate::OracleGrammarCompiler::shared()
            .unwrap()
            .compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let ability = &card.abilities[1];
        assert_eq!(
            ability.spec.targets[0].predicate,
            TargetSpecPredicate::PermanentTypesOtherThanAttachedObject(vec![
                crate::PermanentType::Creature
            ])
        );
        assert_eq!(
            ability.spec.additional_costs,
            [crate::AdditionalCostSpec::Extension(
                crate::AdditionalCostExtension::TapAttachedPermanent
            )]
        );
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            Operation::ApplyAction {
                kind: vizier_rules::ActionKind::CreateContinuousEffect,
                ..
            }
        )));
        let program = ability.program.clone();
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
        assert_eq!(
            catalog.program(catalog.abilities[1].programs.resolution.unwrap()),
            Some(&program)
        );
    }
}

#[cfg(test)]
mod relative_toughness_tests {
    use super::*;

    #[test]
    fn source_relative_toughness_preserves_all_qualifiers() {
        let filter = serde_json::json!({"kind":"AllOf","args":[
            {"kind":"CardType","args":"Creature"},
            {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"AbilityController"}}},
            {"kind":"Property","args":{"property":"Toughness","test":{"kind":"Compare","args":{
                "comparison":"Less","value":{"kind":"ObjectProperty","args":{
                    "object":{"kind":"Source"},"property":"Power","information":"CurrentOrLastKnown"
                }}
            }}}}
        ]});
        let parse = |value| serde_json::from_value::<ir::ObjectFilter>(value).unwrap();
        assert!(relative_creature(&parse(filter.clone())).is_some());
        for (path, replacement) in [
            ("comparison", serde_json::json!("LessOrEqual")),
            ("property", serde_json::json!("Power")),
            ("object", serde_json::json!({"kind":"EventSubject"})),
        ] {
            let mut wrong = filter.clone();
            if path == "comparison" {
                wrong["args"][2]["args"]["test"]["args"]["comparison"] = replacement;
            } else if path == "property" {
                wrong["args"][2]["args"]["property"] = replacement;
            } else {
                wrong["args"][2]["args"]["test"]["args"]["value"]["args"]["object"] = replacement;
            }
            assert!(relative_creature(&parse(wrong)).is_none());
        }
        let mut extra = filter;
        extra["args"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"kind":"Token"}));
        assert!(relative_creature(&parse(extra)).is_none());
    }
}

#[cfg(test)]
mod entered_this_turn_tests {
    use super::*;

    #[test]
    fn entry_history_requires_the_candidate_and_exact_window() {
        let mut filter = serde_json::json!({"kind":"AllOf","args":[
            {"kind":"CardType","args":"Creature"},
            {"kind":"Token"},
            {"kind":"Condition","args":{"kind":"Compare","args":{
                "left":{"kind":"EventHistory","args":{
                    "event":{"ZoneChange":{"from":null,"to":"Battlefield",
                        "objects":{"kind":"SameObject","args":{"kind":"Candidate"}}}},
                    "measure":"Occurrences","window":"ThisTurn"}},
                "test":{"kind":"Compare","args":{"comparison":"GreaterOrEqual",
                    "value":{"kind":"Constant","args":1}}}}}}
        ]});
        let parsed = |value: &serde_json::Value| serde_json::from_value(value.clone()).unwrap();
        assert_eq!(
            entered_this_turn_target(&parsed(&filter)),
            Some(TargetSpecPredicate::PermanentEnteredThisTurn {
                types: vec![crate::PermanentType::Creature],
                tokens_only: true,
            })
        );
        filter["args"][2]["args"]["args"]["left"]["args"]["window"] = serde_json::json!("ThisGame");
        assert_eq!(entered_this_turn_target(&parsed(&filter)), None);
    }
}

fn check_chooser(
    lowering: &mut Lowering,
    scope: &mut Scope,
    target: &ir::TargetSpec,
    position: u32,
    mut chooser: TargetChooser,
) -> Lowered<TargetChooser> {
    let mut other = false;
    if let Some(player) = &target.chooser
        && chooser == TargetChooser::AbilityController
        && let Some(named) = target_chooser::lower(lowering, scope, target, player)?
    {
        chooser = named;
        other = true;
    }
    let at_random = target
        .constraints
        .iter()
        .any(|constraint| matches!(constraint, ir::SelectionConstraint::AtRandom));
    if at_random && random_group(scope, target, chooser) {
        chooser = TargetChooser::Random;
    }
    let restriction = if at_random && chooser != TargetChooser::Random {
        Some("random target choice")
    } else if target.chooser.is_some() && !other {
        Some("a target chosen by a player other than its usual chooser")
    } else if scope.bindings.division.is_some()
        && (position != 2 || !matches!(target.kind, ir::TargetKind::Player))
    {
        Some("a target after a divided amount")
    } else if let Some(gap) = relations::gap(target) {
        return Err(lowering.refuse("TargetSpec", target, NodeCapability::Engine(gap)));
    } else if scope
        .bindings
        .announced_group(target.slot.0)
        .is_none_or(|group| u32::from(group) != position)
    {
        Some("announced targets out of the order of their slots")
    } else {
        None
    };
    if let Some(gap) = restriction {
        return Err(lowering.refuse("TargetSpec", target, NodeCapability::Engine(gap)));
    }
    Ok(chooser)
}

/// The groups that the game can draw: one target of an activated or a
/// triggered ability, with nothing else to say about the choice.
fn random_group(scope: &Scope, target: &ir::TargetSpec, chooser: TargetChooser) -> bool {
    matches!(
        scope.resolution,
        super::bindings::Resolution::Triggered | super::bindings::Resolution::Activated
    ) && chooser == TargetChooser::AbilityController
        && target.chooser.is_none()
        && target.distribute.is_none()
        && matches!(
            target.constraints.as_slice(),
            [ir::SelectionConstraint::AtRandom]
        )
        && matches!(target.count, ir::Count::Exactly(ir::Expr::Constant(1)))
}

#[cfg(test)]
mod opponent_controlled_tests {
    use super::*;
    use crate::oracle_node::CompilePath;
    use vizier_rules::{ContributionKind, DurationKind, Operation};

    #[test]
    fn preacher_chooser_and_tapped_duration_compile_and_link() {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({
            "oracle_id":"d5ea9176-30c1-4152-9086-322f39245f46",
            "name":"Preacher", "layout":"normal", "mana_cost":"{1}{W}{W}",
            "type_line":"Creature — Human Cleric", "power":"1", "toughness":"1",
            "oracle_text":"You may choose not to untap this creature during your untap step.\n{T}: For as long as this creature remains tapped, gain control of target creature of an opponent's choice they control."
        })).unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            compiler.audit_nodes(&source)
        );
        let card = result.unwrap();
        let ability = &card.abilities[1];
        assert_eq!(
            ability.spec.targets[0].chooser,
            TargetChooser::OpponentChosenByAbilityController
        );
        assert!(matches!(&ability.spec.targets[0].predicate,
            TargetSpecPredicate::PermanentCharacteristics { controller: crate::TargetSpecControllerRelation::OpponentOfSourceController, required_types, .. }
                if required_types.as_slice() == [crate::PermanentType::Creature]));
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            Operation::ConstDuration {
                value: DurationKind::WhileSourceRemainsTapped,
                ..
            }
        )));
        assert!(
            ability
                .continuous_programs
                .iter()
                .any(|program| program.operations.iter().any(|op| matches!(
                    op,
                    Operation::EmitContribution {
                        kind: ContributionKind::SetControllerToCapturedPlayer,
                        ..
                    }
                )))
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
        let catalog = crate::build_catalog(vec![card], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }

    #[test]
    fn chooser_controlled_predicate_rejects_unrelated_controller() {
        let value = serde_json::json!({"chooser":{"kind":"OneOf","args":{"kind":"OpponentsOf","args":{"kind":"AbilityController"}}},
            "constraints":[],"count":{"Exactly":{"kind":"Constant","args":1}},"distribute":null,
            "filter":{"kind":"AllOf","args":[{"kind":"CardType","args":"Creature"},
                {"kind":"ControlledBy","args":{"kind":"One","args":{"kind":"OneOf","args":{"kind":"OpponentsOf","args":{"kind":"AbilityController"}}}}}]},
            "kind":{"Object":{"kind":"Permanent","zones":["Battlefield"]}},"players":null,"slot":0});
        let target: ir::TargetSpec = serde_json::from_value(value.clone()).unwrap();
        assert!(chooser_controlled_creature(&target).is_some());
        let mut wrong = value;
        wrong["filter"]["args"][1]["args"]["args"] =
            serde_json::json!({"kind":"AbilityController"});
        let target: ir::TargetSpec = serde_json::from_value(wrong).unwrap();
        assert!(chooser_controlled_creature(&target).is_none());
    }
}

pub(super) fn target_pair_slot(
    target: &ir::TargetSpec,
    predicate: &TargetSpecPredicate,
    count_binding: TargetCountBinding,
    chooser: TargetChooser,
    permanent: bool,
) -> bool {
    permanent
        && count_binding == TargetCountBinding::Fixed
        && chooser == TargetChooser::AbilityController
        && target.constraints.is_empty()
        && target.chooser.is_none()
        && target.distribute.is_none()
        && target.players.is_none()
        && *predicate == TargetSpecPredicate::PermanentTypes(vec![crate::PermanentType::Creature])
}

/// A later condition may ask what a card in a graveyard is, but not whether
/// it has a state that only a permanent has.
pub(super) fn note_card_target(
    scope: &mut Scope,
    target: &ir::TargetSpec,
    register: vizier_rules::Register,
) {
    if target_domain(target, &ir::ObjectKind::Card, ir::EventZone::Graveyard) {
        scope.bindings.card_targets.insert(register);
    }
    if matches!(
        super::zone_groups::graveyard_owners(target),
        Some(super::zone_groups::CardOwners::Controller)
    ) {
        scope.bindings.own_graveyard_targets.insert(register);
    }
    if exiled_card(target) && exiled_with_source_filter(target).is_some() {
        scope.bindings.linked_exile_targets.insert(register);
    }
}

fn bind_graveyard_target(
    scope: &mut Scope,
    predicate: &TargetSpecPredicate,
    register: vizier_rules::Register,
) {
    if *predicate == TargetSpecPredicate::SourceControllerGraveyardCreatureWithMutate {
        scope.bindings.controller_graveyard_targets.insert(register);
    }
    if matches!(predicate, TargetSpecPredicate::SourceControllerZoneCards {
        zone: crate::AbilityZone::Graveyard, card_types,
    } if card_types == &[crate::PermanentType::Creature])
    {
        scope.bindings.returnable_creatures.insert(register);
    }
}

#[test]
fn grouped_token_damage_target_preserves_recipient_and_total() {
    let target = serde_json::json!({
        "chooser":null,"constraints":[],"count":{"Exactly":{"kind":"Constant","args":1}},
        "distribute":null,"filter":{"kind":"AllOf","args":[
            {"kind":"AnyOf","args":[{"kind":"CardType","args":"Instant"},{"kind":"CardType","args":"Sorcery"}]},
            {"kind":"InZone","args":{"Players":{"zone":"Graveyard","players":{"kind":"One","args":{"kind":"EventSubject"}}}}},
            {"kind":"Property","args":{"property":"ManaValue","test":{"kind":"Compare","args":{"comparison":"Equal","value":{"kind":"EventAmount"}}}}}
        ]},"kind":{"Object":{"kind":"Card","zones":["Graveyard"]}},"players":null,"slot":0
    });
    let scope = Scope {
        subject_role: super::event_subject::Role::TokenCombatDamagePlayer,
        ..Scope::default()
    };
    let parsed: ir::TargetSpec = serde_json::from_value(target.clone()).unwrap();
    assert!(captured_token_damage_spell(&scope, &parsed));
    let announcement: ir::Announcement = serde_json::from_value(serde_json::json!({
        "modes": null, "targets": [target.clone()]
    }))
    .unwrap();
    let mut bound_scope = Scope {
        resolution: super::bindings::Resolution::Triggered,
        subject_role: super::event_subject::Role::TokenCombatDamagePlayer,
        ..Scope::default()
    };
    let lowered = lower_announcement(
        &mut Lowering::default(),
        &mut bound_scope,
        &announcement,
        false,
    )
    .unwrap();
    assert_eq!(
        lowered[0].predicate,
        TargetSpecPredicate::CapturedCombatDamageGraveyardSpell
    );
    assert!(!captured_token_damage_spell(&Scope::default(), &parsed));
    for (path, replacement) in [
        ("/filter/args/0/args/1/args", serde_json::json!("Creature")),
        (
            "/filter/args/1/args/Players/players/args/kind",
            serde_json::json!("AbilityController"),
        ),
        (
            "/filter/args/2/args/test/args/comparison",
            serde_json::json!("Greater"),
        ),
    ] {
        let mut changed = target.clone();
        *changed.pointer_mut(path).unwrap() = replacement;
        let parsed: ir::TargetSpec = serde_json::from_value(changed).unwrap();
        assert!(!captured_token_damage_spell(&scope, &parsed));
    }
}
