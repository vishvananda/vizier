//! Stack traits are tested on the announced target. An ability's source
//! type is distinct from the qualities of that ability (113.7a, 115.1).
use crate::TargetSpecPredicate;
use oracle_ir_grammar::model::ir;

pub(super) fn predicate(target: &ir::TargetSpec) -> Option<TargetSpecPredicate> {
    let ir::TargetKind::Object(domain) = &target.kind else {
        return None;
    };
    if domain.zones != [ir::EventZone::Stack]
        || target.players.is_some()
        || target.distribute.is_some()
        || !matches!(target.count, ir::Count::Exactly(ir::Expr::Constant(1)))
    {
        return None;
    }
    older_predicate(domain, target)
        .or_else(|| super::retarget::stack_object(&domain.kind, &target.filter))
}

fn older_predicate(
    domain: &ir::ObjectDomain,
    target: &ir::TargetSpec,
) -> Option<TargetSpecPredicate> {
    if domain.kind == ir::ObjectKind::Spell {
        if let Some(types) = controlled_types(&target.filter) {
            return Some(TargetSpecPredicate::SpellCardTypesControlledBySourceController(types));
        }
        if matches!(
            target.filter,
            ir::ObjectFilter::OnStack(ir::StackTrait::SingleTarget)
        ) {
            return Some(TargetSpecPredicate::SpellWithSingleTarget);
        }
        if let ir::ObjectFilter::TargetsAny(recipients) = &target.filter
            && matches!(
                recipients.as_ref(),
                ir::Recipients::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
            )
        {
            return Some(TargetSpecPredicate::SpellTargetingSource);
        }
        if let ir::ObjectFilter::AllOf(filters) = &target.filter
            && instant_or_aura_targeting_own_permanent(filters)
        {
            return Some(
                TargetSpecPredicate::SpellCardTypesTargetingSourceControllerPermanent {
                    card_types: vec!["instant".to_owned()],
                    aura: true,
                },
            );
        }
    }
    if domain.kind != ir::ObjectKind::Ability {
        return None;
    }
    if activated_or_triggered(&target.filter) {
        return Some(TargetSpecPredicate::ActivatedOrTriggeredAbility);
    }
    activated_source(&target.filter)
}

fn controlled_types(filter: &ir::ObjectFilter) -> Option<Vec<String>> {
    use ir::ObjectFilter::{AllOf, AnyOf, CardType, ControlledBy};
    let AllOf(filters) = filter else { return None };
    let ([ControlledBy(player), AnyOf(types)] | [AnyOf(types), ControlledBy(player)]) =
        filters.as_slice()
    else {
        return None;
    };
    if !matches!(player, ir::PlayerSet::One(ir::PlayerRef::AbilityController)) || types.is_empty() {
        return None;
    }
    let mut names = types
        .iter()
        .map(|kind| {
            let CardType(card_type) = kind else {
                return None;
            };
            Some(
                super::vocabulary::card_type(card_type)?
                    .oracle_name()
                    .to_owned(),
            )
        })
        .collect::<Option<Vec<_>>>()?;
    names.sort_unstable();
    names.dedup();
    Some(names)
}

pub(crate) fn instant_or_aura_targeting_own_permanent(filters: &[ir::ObjectFilter]) -> bool {
    use ir::{ObjectFilter as Filter, ObjectSet, PlayerRef, PlayerSet, Recipients};
    use oracle_ir_grammar::model::mtg_types::{CardType, SubType};
    let ([Filter::AnyOf(types), Filter::TargetsAny(recipients)]
    | [Filter::TargetsAny(recipients), Filter::AnyOf(types)]) = filters
    else {
        return false;
    };
    matches!(
        types.as_slice(),
        [
            Filter::Subtype(SubType::Aura),
            Filter::CardType(CardType::Instant)
        ] | [
            Filter::CardType(CardType::Instant),
            Filter::Subtype(SubType::Aura)
        ]
    ) && matches!(
        recipients.as_ref(),
        Recipients::Objects(ObjectSet::Zone {
            kind: ir::ObjectKind::Permanent,
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            filter: Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController)),
        })
    )
}

pub(crate) fn activated_source(filter: &ir::ObjectFilter) -> Option<TargetSpecPredicate> {
    use ir::ObjectFilter::{AbilityOf, AllOf, CardType, OnStack};
    let AllOf(filters) = filter else {
        return None;
    };
    let ([OnStack(ir::StackTrait::Activated), AbilityOf(source)]
    | [AbilityOf(source), OnStack(ir::StackTrait::Activated)]) = filters.as_slice()
    else {
        return None;
    };
    let CardType(kind) = source.as_ref() else {
        return None;
    };
    Some(TargetSpecPredicate::ActivatedAbilityFromSourceTypes(vec![
        super::vocabulary::permanent_type(kind)?,
    ]))
}

pub(crate) fn activated_or_triggered(filter: &ir::ObjectFilter) -> bool {
    use ir::ObjectFilter::{AnyOf, OnStack};
    use ir::StackTrait::{Activated, Triggered};
    let AnyOf(types) = filter else {
        return false;
    };
    matches!(
        types.as_slice(),
        [OnStack(Activated), OnStack(Triggered)] | [OnStack(Triggered), OnStack(Activated)]
    )
}

pub(super) fn new_targets_gap(targets: &ir::NewTargets) -> Option<&'static str> {
    match targets {
        ir::NewTargets::Must | ir::NewTargets::AnyNumber => None,
        ir::NewTargets::May | ir::NewTargets::Same => Some("an optional change of targets"),
        ir::NewTargets::To(_) => Some("a new target that the effect names"),
        ir::NewTargets::ToPlayers(_) => Some("a new target that must be a player"),
        ir::NewTargets::Random(_) => Some("a new target chosen at random"),
        ir::NewTargets::Each(_) | ir::NewTargets::EachLegal | ir::NewTargets::EachPlayer(_) => {
            Some("a different new target for each copy")
        }
    }
}

/// `Counter`: the countered card goes to the graveyard of its owner, or to the
/// zone that the effect names instead (rule 701.6a).
pub(super) fn counter(
    lowering: &mut super::context::Lowering,
    scope: &mut super::bindings::Scope,
    operation: &ir::Operation,
    objects: &ir::ObjectSet,
    destination: &ir::MovementDestination,
    destination_when: Option<&ir::ObjectFilter>,
) -> super::context::Lowered<()> {
    use vizier_rules::ActionKind;
    let plain =
        destination_when.is_none() && matches!(countered_destination(destination), Ok(None));
    if let Some(swept) = super::stack_sweep::counter(lowering, scope, operation, objects, plain) {
        return swept;
    }
    scope.countered_subject |= super::operation::is_event_subject(objects);
    let destination = if destination_when.is_some() {
        Err("a destination that depends on the countered spell")
    } else {
        countered_destination(destination)
    };
    let destination = match destination {
        Ok(destination) => destination,
        Err(gap) => {
            return Err(lowering.refuse(
                "Operation",
                operation,
                super::context::NodeCapability::Engine(gap),
            ));
        }
    };
    let kind = if destination.is_some() {
        ActionKind::CounterStackObjectTo
    } else {
        ActionKind::CounterStackObject
    };
    super::operation::single_object_action(lowering, scope, objects, kind, destination)
}

/// `None` is the graveyard. A card arrival with counters or states is a change
/// that the countered card cannot take.
fn countered_destination(
    destination: &ir::MovementDestination,
) -> Result<Option<vizier_rules::CounterDestination>, &'static str> {
    use ir::MovementDestination as To;
    use vizier_rules::CounterDestination;
    let plain =
        |arrival: &ir::CardArrival| arrival.counters.is_empty() && arrival.states.is_empty();
    let changed = "counters or abilities on a countered card";
    match destination {
        To::OwnersGraveyard(arrival) if plain(arrival) => Ok(None),
        To::OwnersHand(arrival) if plain(arrival) => Ok(Some(CounterDestination::OwnersHand)),
        To::Exile {
            visibility: ir::ExileVisibility::FaceUp,
            arrival,
        } if arrival.counters.is_empty() && arrival.states.is_empty() => {
            Ok(Some(CounterDestination::Exile))
        }
        To::OwnersGraveyard(_) | To::OwnersHand(_) | To::Exile { .. } => Err(changed),
        To::Library {
            position,
            order: ir::MovementOrder::DestinationDefault,
            arrival,
        } if plain(arrival) => match position {
            ir::LibraryPosition::Top => Ok(Some(CounterDestination::LibraryTop)),
            ir::LibraryPosition::Bottom => Ok(Some(CounterDestination::LibraryBottom)),
            ir::LibraryPosition::Shuffled
            | ir::LibraryPosition::FromTop(_)
            | ir::LibraryPosition::BottomRandom
            | ir::LibraryPosition::TopOrBottom { .. } => {
                Err("a chosen or shuffled library position for a countered card")
            }
        },
        To::Library { .. } => Err("a chosen or shuffled library position for a countered card"),
        To::Battlefield { .. } => Err("a countered spell that enters the battlefield"),
        To::Hand { .. } => Err("a countered card that goes to a named player"),
        To::CommandZone(_) | To::Ante(_) | To::OwnersPlanarDeck { .. } => {
            Err("a countered card that goes to that zone")
        }
    }
}

/// The listed colors and the definition of typed changes that a copy takes.
/// Listed colors alone have their own operands on a copy of a target spell.
/// Every other exception is one definition.
fn copy_exceptions(
    lowering: &mut super::context::Lowering,
    operation: &ir::Operation,
    exceptions: &Vec<ir::CopyException>,
    may_retarget: bool,
) -> super::context::Lowered<(
    Option<Vec<crate::ManaColor>>,
    Option<crate::authoring::TokenSpec>,
)> {
    use super::context::NodeCapability;

    Ok(match exceptions.as_slice() {
        [] => (None, None),
        [
            ir::CopyException::Colors {
                mode: ir::ChangeMode::Set,
                colors: ir::CopyColors::Listed(colors),
            },
        ] => (Some(listed_colors(lowering, exceptions, colors)?), None),
        _ => {
            let definition = super::tokens::copy::exception_definition(
                lowering,
                "Operation",
                operation,
                exceptions,
            )?;
            // The new targets are offered for the values that are copied.
            // A changed type or color could change which of them are legal.
            if may_retarget
                && definition
                    .copy_changes
                    .iter()
                    .copied()
                    .any(changes_target_legality)
            {
                return Err(lowering.refuse(
                    "CopyException",
                    exceptions,
                    NodeCapability::Engine("new targets for a copy of another type or color"),
                ));
            }
            (None, Some(definition))
        }
    })
}

/// "It" in the trigger on an activation or a cast that keeps the observed
/// spell or ability, also after that left the stack (rule 608.2h).
fn observed_on_stack(role: super::event_subject::Role, object: &ir::ObjectRef) -> bool {
    role == super::event_subject::Role::StackObject
        && matches!(
            object,
            ir::ObjectRef::EventStackObject | ir::ObjectRef::EventSubject
        )
}

/// Copies of the observed spell with the exceptions `listed`, which apply
/// only to a permanent spell where the second of `ways` says so.
fn copy_with_exceptions(
    lowering: &mut super::context::Lowering,
    scope: &mut super::bindings::Scope,
    observed: vizier_rules::Register,
    (actor, times): (&ir::PlayerRef, &ir::Expr),
    (may_retarget, permanent_only): (bool, bool),
    listed: Option<crate::authoring::TokenSpec>,
) -> super::context::Lowered<()> {
    let count = super::values::nonnegative(lowering, scope, times)?;
    let mut inputs = vec![observed, count];
    let other = !matches!(actor, ir::PlayerRef::AbilityController);
    let retarget = scope.emitter.register(vizier_rules::ValueType::Bool);
    scope.emitter.push(vizier_rules::Operation::ConstBool {
        out: retarget,
        value: may_retarget,
    });
    inputs.push(retarget);
    copy_options(lowering, scope, actor, other, listed, &mut inputs)?;
    if permanent_only {
        let guard = scope.emitter.register(vizier_rules::ValueType::Bool);
        scope.emitter.push(vizier_rules::Operation::ConstBool {
            out: guard,
            value: true,
        });
        inputs.push(guard);
    }
    super::operation::apply(
        scope,
        vizier_rules::ActionKind::CopyStackObject,
        inputs,
        vizier_rules::MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}

/// Lower one copy of a spell. A generic target register alone does not
/// establish that the announced target is a spell on the stack.
pub(super) fn copy_on_stack(
    lowering: &mut super::context::Lowering,
    scope: &mut super::bindings::Scope,
    operation: &ir::Operation,
) -> super::context::Lowered<()> {
    use super::bindings::Extent;
    use super::context::NodeCapability;
    use vizier_rules::{ActionKind, Operation, ValueType};

    let ir::Operation::CopyOnStack {
        actor,
        object,
        card,
        exceptions,
        times,
        targets,
    } = operation
    else {
        unreachable!("the caller selects CopyOnStack");
    };
    let ir::PlayerSet::One(actor) = actor else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("copies that several players control"),
        ));
    };
    if card.is_some() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("a copy of a card on the stack"),
        ));
    }
    // One copy for each new target.
    let recipients = match targets {
        ir::NewTargets::EachLegal => Some(None),
        ir::NewTargets::Each(set) | ir::NewTargets::To(set) => Some(Some(set)),
        ir::NewTargets::Same
        | ir::NewTargets::May
        | ir::NewTargets::Must
        | ir::NewTargets::AnyNumber
        | ir::NewTargets::ToPlayers(_)
        | ir::NewTargets::Random(_)
        | ir::NewTargets::EachPlayer(_) => None,
    };
    if let Some(recipients) = recipients {
        return super::copy_each::lower(
            lowering,
            scope,
            &super::copy_each::Copy {
                operation,
                actor,
                object,
                times,
                exceptions,
                recipients,
            },
        );
    }
    let once = matches!(times, ir::Expr::Constant(1));

    let may_retarget = match targets {
        ir::NewTargets::May => true,
        ir::NewTargets::Same => false,
        ir::NewTargets::Must
        | ir::NewTargets::AnyNumber
        | ir::NewTargets::To(_)
        | ir::NewTargets::Each(_)
        | ir::NewTargets::ToPlayers(_)
        | ir::NewTargets::Random(_)
        | ir::NewTargets::EachLegal
        | ir::NewTargets::EachPlayer(_) => {
            let gap = new_targets_gap(targets).unwrap_or("copies that must change targets");
            return Err(lowering.refuse("NewTargets", targets, NodeCapability::Engine(gap)));
        }
    };
    // "If it's a permanent spell, the copy has ...": the exceptions apply to
    // a copy that becomes a token (rules 707.9a and 707.10f).
    let (permanent_only, exceptions) = match exceptions.as_slice() {
        [ir::CopyException::IfPermanentSpell(guarded)] => (true, guarded),
        _ => (false, exceptions),
    };
    if permanent_only
        && (scope.bindings.announces() || !names_cast_spell(scope.subject_role, object))
    {
        return Err(lowering.refuse(
            "CopyException",
            exceptions,
            NodeCapability::Engine("permanent exceptions of a copy of a targeted object"),
        ));
    }
    let (colors, listed) = copy_exceptions(lowering, operation, exceptions, may_retarget)?;

    if let ir::ObjectRef::Target { slot, index } = object {
        let target = scope
            .bindings
            .target(slot.0, *index)
            .map(|binding| binding.register);
        let spell = target.is_some_and(|target| scope.bindings.spell_targets.contains(&target));
        let Some(target) =
            target.filter(|target| spell || scope.bindings.stack_targets.contains(target))
        else {
            return Err(lowering.refuse(
                "ObjectRef",
                object,
                NodeCapability::Engine("a copy of a target that may not be on the stack"),
            ));
        };
        // One copy of a target spell has its own action, which the resolution
        // cannot pause in front of a later instruction or in a branch, or
        // after another copy or new targets. Those, several copies and a copy of an ability
        // are made by the action that copies an object.
        let followed = (!scope.final_step
            || scope.extent == Extent::Branch
            || scope.emitter.applies(ActionKind::CopyStackObject)
            || scope.emitter.applies(ActionKind::RetargetStackObject))
            && colors.is_none()
            && listed.is_none();
        if !spell || !once || followed {
            if colors.is_some() || listed.is_some() {
                return Err(lowering.refuse(
                    "Operation",
                    operation,
                    NodeCapability::Engine(
                        "exceptions of a copy of an ability or of several copies",
                    ),
                ));
            }
            let object = super::object_refs::object_of(scope, target);
            return copy_object(
                lowering,
                scope,
                operation,
                actor,
                object,
                times,
                may_retarget,
            );
        }
        let replace = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::ConstBool {
            out: replace,
            value: colors.is_some(),
        });
        let bits = colors
            .as_deref()
            .unwrap_or_default()
            .iter()
            .fold(0_u8, |bits, color| bits | color.runtime_bit());
        let mask = scope.emitter.constant(i64::from(bits));
        let retarget = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::ConstBool {
            out: retarget,
            value: may_retarget,
        });
        let mut inputs = vec![target, replace, mask, retarget];
        let other = !matches!(actor, ir::PlayerRef::AbilityController);
        copy_options(lowering, scope, actor, other, listed, &mut inputs)?;
        super::operation::apply(scope, ActionKind::CopyTargetSpell, inputs, 1);
        return Ok(());
    }
    if matches!(object, ir::ObjectRef::EventStackObject)
        && matches!(
            scope.subject_role,
            super::event_subject::Role::ActivatedStackAbility
                | super::event_subject::Role::AttachedActivatedStackAbility
        )
        && scope.extent == Extent::Whole
        && !scope.bindings.announces()
        // The branch of a resolution payment is a block with nothing before it.
        && scope.emitter.nothing_precedes()
        && may_retarget
        && colors.is_none()
        && listed.is_none()
        && once
        && matches!(actor, ir::PlayerRef::AbilityController)
    {
        // The activation collector supplies the controller followed by the
        // original stack ability, even if that ability has since resolved.
        scope.emitter.parameter(ValueType::Player);
        let observed = scope.emitter.parameter(ValueType::Object);
        let count = scope.emitter.constant(1);
        super::operation::apply(scope, ActionKind::CopyStackObject, vec![observed, count], 1);
        scope.activated_stack_read = true;
        return Ok(());
    }
    if (names_cast_spell(scope.subject_role, object)
        || observed_on_stack(scope.subject_role, object) && listed.is_none())
        && !scope.bindings.announces()
        && colors.is_none()
    {
        // The cast event captures the original stack incarnation, which may
        // already have left the stack when this trigger resolves. Each
        // branch that copies reads the same parameter. The frame checks
        // that no other effect stands beside a copy.
        // The spell that was cast is the source of its own cast trigger, so
        // a filter that reads the source reads the same parameter. Another
        // spell has its own, which must be read before any other object.
        let observed = observed_spell(scope);
        if listed.is_some() {
            let ways = (may_retarget, permanent_only);
            return copy_with_exceptions(lowering, scope, observed, (actor, times), ways, listed);
        }
        return copy_object(
            lowering,
            scope,
            operation,
            actor,
            observed,
            times,
            may_retarget,
        );
    }
    // The resolving spell copies itself as its last instruction, so that
    // another player can control the copy (rules 707.10 and 707.10c).
    if matches!(object, ir::ObjectRef::Source)
        && scope.resolution == super::bindings::Resolution::Spell
        && may_retarget
        && colors.is_none()
        && listed.is_none()
        && once
    {
        let copier = lowering.field("actor", |lowering| {
            super::players::lower_player(lowering, scope, actor)
        })?;
        super::operation::apply(scope, ActionKind::CopyResolvingSpell, vec![copier], 1);
        return Ok(());
    }
    let gap = if matches!(object, ir::ObjectRef::Source)
        && scope.resolution == super::bindings::Resolution::Spell
    {
        // A spell resolves a copy only of the spell that it targets.
        "a copy of the resolving spell"
    } else if !matches!(actor, ir::PlayerRef::AbilityController) {
        "a copy that another player controls"
    } else {
        "this copy of an observed stack object"
    };
    Err(lowering.refuse("ObjectRef", object, NodeCapability::Engine(gap)))
}

/// `times` copies of one spell or ability, each with its own targets (rule
/// 707.10).
fn copy_object(
    lowering: &mut super::context::Lowering,
    scope: &mut super::bindings::Scope,
    operation: &ir::Operation,
    actor: &ir::PlayerRef,
    object: vizier_rules::Register,
    times: &ir::Expr,
    may_retarget: bool,
) -> super::context::Lowered<()> {
    use super::context::NodeCapability;
    use vizier_rules::{ActionKind, Operation, ValueType};
    // The action makes no more than its item bound, as for storm.
    if matches!(times, ir::Expr::Constant(n)
        if !(0..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(n))
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("more copies than one action makes"),
        ));
    }
    let count = super::values::nonnegative(lowering, scope, times)?;
    let mut inputs = vec![object, count];
    let other = !matches!(actor, ir::PlayerRef::AbilityController);
    if !may_retarget || other {
        let retarget = scope.emitter.register(ValueType::Bool);
        scope.emitter.push(Operation::ConstBool {
            out: retarget,
            value: may_retarget,
        });
        inputs.push(retarget);
    }
    copy_options(lowering, scope, actor, other, None, &mut inputs)?;
    super::operation::apply(
        scope,
        ActionKind::CopyStackObject,
        inputs,
        vizier_rules::MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}

/// The operands after the choice of new targets: the player who controls the
/// copies, then the definition of the exceptions.
fn copy_options(
    lowering: &mut super::context::Lowering,
    scope: &mut super::bindings::Scope,
    actor: &ir::PlayerRef,
    other: bool,
    listed: Option<crate::authoring::TokenSpec>,
    inputs: &mut Vec<vizier_rules::Register>,
) -> super::context::Lowered<()> {
    if other || listed.is_some() {
        inputs.push(lowering.field("actor", |lowering| {
            super::players::lower_player(lowering, scope, actor)
        })?);
    }
    if let Some(definition) = listed {
        inputs.push(scope.emitter.parameter(vizier_rules::ValueType::Definition));
        scope.tokens.push(definition);
    }
    Ok(())
}

pub(super) fn changes_target_legality(
    change: vizier_content_magic::token_copy_program::CopyChange,
) -> bool {
    use vizier_content_magic::token_copy_program::CopyChange;
    match change {
        CopyChange::SetCardTypes
        | CopyChange::AddCardTypes
        | CopyChange::SetCreatureTypes
        | CopyChange::AddCreatureTypes
        | CopyChange::SetArtifactTypes
        | CopyChange::SetColors
        | CopyChange::AddColors => true,
        CopyChange::RemoveSupertypes
        | CopyChange::AddSupertypes
        | CopyChange::SetPowerToughness
        | CopyChange::AddAbilities
        | CopyChange::SetName => false,
    }
}

fn listed_colors(
    lowering: &mut super::context::Lowering,
    exceptions: &Vec<ir::CopyException>,
    colors: &[ir::ManaColor],
) -> super::context::Lowered<Vec<crate::ManaColor>> {
    use super::context::NodeCapability;
    let mut result = Vec::with_capacity(colors.len());
    for color in colors {
        let Some(color) = super::vocabulary::fixed_color(color) else {
            return Err(lowering.refuse(
                "CopyException",
                exceptions,
                NodeCapability::Engine("copy colors chosen at resolution"),
            ));
        };
        if color == crate::ManaColor::Colorless || result.contains(&color) {
            return Err(lowering.refuse(
                "CopyException",
                exceptions,
                NodeCapability::Engine("a colorless or repeated copy color"),
            ));
        }
        result.push(color);
    }
    Ok(result)
}

/// The spell that the trigger saw being cast, as an object parameter. It is
/// the source of its own cast trigger.
pub(super) fn observed_spell(scope: &mut super::bindings::Scope) -> vizier_rules::Register {
    let own_cast = scope.subject_role == super::event_subject::Role::OwnCast;
    let own = own_cast.then(|| scope.source_object()).flatten();
    let observed = own.unwrap_or_else(|| {
        *scope
            .observed_stack_object
            .get_or_insert_with(|| scope.emitter.parameter(vizier_rules::ValueType::Object))
    });
    if own_cast && own.is_none() {
        scope.bindings.bind_cast_source(observed);
    }
    observed
}

/// Whether the reference names the spell that the trigger saw being cast.
/// Only "when you cast this spell" makes the source that spell.
pub(super) fn names_cast_spell(role: super::event_subject::Role, object: &ir::ObjectRef) -> bool {
    use super::event_subject::Role;
    if matches!(object, ir::ObjectRef::Source) {
        return role == Role::OwnCast;
    }
    matches!(
        object,
        ir::ObjectRef::EventSubject | ir::ObjectRef::EventStackObject
    ) && matches!(role, Role::CastSpell | Role::OwnCast)
}

/// The target predicate carries both the announcement constraint and
/// the player-only reassignment condition on resolution (115.7a).
pub(crate) fn twice_target_value(modifiers: &[ir::Change]) -> bool {
    use ir::Expr;
    let [
        ir::Change::ActivationRule(ir::ActivationRule::XIs(ir::NumberTest::Compare {
            comparison: ir::Comparison::Equal,
            value: Expr::Multiply(factor, value),
        })),
    ] = modifiers
    else {
        return false;
    };
    if !matches!(factor.as_ref(), Expr::Constant(2))
        || !matches!(value.as_ref(), Expr::ObjectProperty {
            object, property: ir::Property::ManaValue, information: ir::Information::CurrentOrLastKnown,
        } if is_spell_target(object))
    {
        return false;
    }
    true
}

fn is_spell_target(object: &ir::ObjectRef) -> bool {
    matches!(
        object,
        ir::ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0
        }
    )
}

pub(crate) fn guarded_player_change(body: &ir::Program) -> bool {
    use ir::{
        Condition, Instruction::If, ObjectFilter as Filter, Operation,
        PlayerRef::AbilityController, PlayerSet, PlayerSet::One, Recipients,
    };
    let [
        If {
            condition:
                Condition::ObjectMatches {
                    object,
                    filter: Filter::TargetsAny(recipients),
                },
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    otherwise.instructions.is_empty()
        && is_spell_target(object)
        && matches!(
            recipients.as_ref(),
            Recipients::Players(One(AbilityController))
        )
        && matches!(then.instructions.as_slice(), [ir::Instruction::Effect {operation:Operation::Retarget {
            actor: One(AbilityController), object,
            targets: ir::NewTargets::ToPlayers(PlayerSet::All),
            suppress_triggers: None,
        },..}] if is_spell_target(object))
}

/// An X defined by the spell's mana value is neither freely chosen
/// nor a resolution input. Its one constraint is part of the target.
pub(super) fn player_change_limits(
    origin: &ir::ActivationOrigin,
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    body: &ir::Program,
) -> Option<ir::ActivationLimits> {
    (matches!(origin, ir::ActivationOrigin::Ordinary)
        && twice_target_value(&limits.modifiers)
        && guarded_player_change(body)
        && matches!(cost.parts.as_slice(), [ir::CostPart::Mana(symbols),ir::CostPart::TapSymbol] if matches!(symbols.as_slice(), [ir::ManaSymbol::X])))
    .then(|| ir::ActivationLimits {modifiers: Vec::new(), ..limits.clone()})
}

pub(super) fn player_change(
    lowering: &mut super::context::Lowering,
    announcement: &ir::Announcement,
) -> super::context::Lowered<super::frame::NodeBody> {
    use super::{bindings::Scope, context::NodeCapability, frame::NodeBody};
    let mut scope = Scope::default();
    let mut targets =
        super::targets::lower_announcement(lowering, &mut scope, announcement, false)?;
    if let [target] = targets.as_mut_slice()
        && target.predicate == TargetSpecPredicate::SpellWithSingleTarget
        && let Some(spell) = scope.bindings.single_target_spell
    {
        target.predicate = TargetSpecPredicate::SpellWithSingleTargetAtChosenXHalfManaValue;
        // "The new target must be a player" (rule 115.7a).
        let chooser = scope.controller();
        let object = super::object_refs::object_of(&mut scope, spell);
        let rule = scope.emitter.constant(
            vizier_content_magic::RetargetRule {
                change: vizier_content_magic::RetargetChange::All,
                players_only: true,
                may_decline: false,
                creatures_only: false,
                control: vizier_content_magic::RetargetControl::Kept,
            }
            .operand(),
        );
        super::operation::apply(
            &mut scope,
            vizier_rules::ActionKind::RetargetStackObject,
            vec![object, chooser, rule],
            1,
        );
        return Ok(NodeBody {
            targets,
            ..NodeBody::from_program(scope.emitter.finish(vizier_rules::ProgramKind::Resolution))
        });
    }
    Err(lowering.refuse(
        "Announcement",
        announcement,
        NodeCapability::Binding("spell defining X"),
    ))
}

#[test]
fn stack_targets_and_public_choice_prefixes_keep_their_bindings() {
    use super::{CompilePath, tests::probe_source};
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (kind, text) in [
        (
            "Instant",
            "Counter target activated ability from an artifact source.",
        ),
        (
            "Artifact",
            "{1}{G}, {T}: Counter target activated ability from an artifact source.",
        ),
        (
            "Instant",
            "Change the target of target spell with a single target.",
        ),
        ("Instant", "Counter target spell. Untap up to four lands."),
        (
            "Instant",
            "Counter target noncreature spell. Untap up to three lands.",
        ),
        (
            "Instant",
            "Return target creature to its owner's hand. Untap up to two lands.",
        ),
    ] {
        let source = probe_source(kind, text);
        let (path, node) = compiler.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{text}: {:?}",
            compiler.audit_nodes(&source)
        );
        let card = node.unwrap();
        let ability = &card.abilities[0];
        assert!(ability.spec.effects.is_empty());
    }
}

#[test]
fn stack_target_fixtures_compile_with_trigger_and_modes() {
    use super::CompilePath;
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (name, check_trigger, check_modes) in [
        ("Reflecting Mirror", false, false),
        ("Kuldotha Flamefiend", true, false),
        ("Brokers Confluence", false, true),
    ] {
        let card: crate::CardSource = serde_json::from_str(
            crate::published_test_sources::supported_source()
                .lines()
                .find(|s| s.contains(&format!("\"name\":\"{name}\"")))
                .unwrap(),
        )
        .unwrap();
        let (path, node) = compiler.compile_with_path(&card, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{name}: {:?}",
            compiler.audit_nodes(&card)
        );
        let node = node.unwrap();
        let ability = &node.abilities[0];
        assert!(ability.spec.effects.is_empty());
        if check_trigger {
            let trigger = ability.spec.trigger.as_ref().unwrap();
            assert_eq!(trigger.subject, crate::TriggerSubject::Source);
            assert_eq!(
                vizier_content_magic::chosen_damage_division(&ability.program),
                Some((1, crate::NumberExpr::Constant(4)))
            );
        } else if check_modes {
            assert_eq!(ability.modes.len(), 3);
        }
    }
}

#[test]
fn every_entry_mode_resolves_as_a_trigger_with_its_own_targets() {
    use super::{CompilePath, tests::probe_source};
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for text in [
        "When this creature enters, choose one —\n• Put a +1/+1 counter on target creature.\n• Proliferate.",
        "When this creature enters, choose one —\n• Counter target activated or triggered ability.\n• Tap up to one target artifact or creature. Put a stun counter on it.",
    ] {
        let mut card = probe_source("Creature", text);
        card.power = Some("1".into());
        card.toughness = Some("1".into());
        let (path, result) = compiler.compile_with_path(&card, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{text}: {:?}",
            compiler.audit_nodes(&card)
        );
        let card = result.unwrap();
        let modes = &card.abilities[0].modes;
        assert_eq!(modes.len(), text.matches('•').count());
        assert!(
            modes
                .iter()
                .all(|m| m.program.kind == vizier_rules::ProgramKind::TriggerResolution)
        );
        assert_eq!(modes[0].targets.len(), 1);
        if text.contains("Proliferate") {
            assert!(modes[1].targets.is_empty());
        } else {
            assert_eq!(
                modes[0].targets[0].predicate,
                crate::TargetSpecPredicate::ActivatedOrTriggeredAbility
            );
            assert_eq!(modes[1].targets[0].minimum, 0);
        }
    }
}

#[cfg(test)]
mod copy_on_stack_tests {
    use super::super::{bindings::Scope, context::Lowering};
    use super::*;
    use vizier_rules::{ActionKind, Capability, Operation, ProgramKind, ValueType};

    fn copy(object: ir::ObjectRef) -> ir::Operation {
        ir::Operation::CopyOnStack {
            actor: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            object,
            card: None,
            exceptions: Vec::new(),
            times: ir::Expr::Constant(1),
            targets: ir::NewTargets::May,
        }
    }

    #[test]
    fn target_copy_preserves_operands_and_refuses_unbound_domains() {
        let object = ir::ObjectRef::Target {
            slot: ir::TargetSlot(2),
            index: 0,
        };
        let mut operation = copy(object);
        if let ir::Operation::CopyOnStack { exceptions, .. } = &mut operation {
            exceptions.push(ir::CopyException::Colors {
                mode: ir::ChangeMode::Set,
                colors: ir::CopyColors::Listed(vec![ir::ManaColor::Red]),
            });
        }
        let mut scope = Scope::default();
        let target = scope.emitter.target(ValueType::Target);
        scope.bindings.bind_target(2, 0, target, false);
        assert!(copy_on_stack(&mut Lowering::default(), &mut scope, &operation).is_err());
        scope.bindings.spell_targets.insert(target);
        copy_on_stack(&mut Lowering::default(), &mut scope, &operation).unwrap();
        let program = scope.emitter.finish(ProgramKind::Resolution);
        assert_eq!(program.parameters, [target]);
        assert!(
            program
                .required_capabilities
                .contains(&Capability::CoreAction(ActionKind::CopyTargetSpell))
        );
        assert!(matches!(program.operations.as_slice(), [
            Operation::ConstBool { out: replace, value: true },
            Operation::ConstInt { out: colors, value },
            Operation::ConstBool { out: retarget, value: true },
            Operation::ApplyAction { kind: ActionKind::CopyTargetSpell, inputs, continuation_slot: Some(0), item_bound: 1 },
            Operation::Return,
        ] if *value == i64::from(crate::ManaColor::Red.runtime_bit()) && inputs == &[target, *replace, *colors, *retarget]));
    }

    #[test]
    fn a_copy_of_another_type_takes_no_new_targets() {
        use oracle_ir_grammar::model::mtg_types::CardType;
        // New targets are offered for the values that are copied, so a copy
        // of another type cannot take them. No printed card has both.
        for (offered, accepted) in [(ir::NewTargets::Same, true), (ir::NewTargets::May, false)] {
            let mut operation = copy(ir::ObjectRef::EventSubject);
            if let ir::Operation::CopyOnStack {
                exceptions,
                targets,
                ..
            } = &mut operation
            {
                exceptions.push(ir::CopyException::AddCardTypes(vec![CardType::Artifact]));
                *targets = offered;
            }
            let mut scope = Scope {
                subject_role: super::super::event_subject::Role::CastSpell,
                ..Scope::default()
            };
            let lowered = copy_on_stack(&mut Lowering::default(), &mut scope, &operation);
            assert_eq!(lowered.is_ok(), accepted);
        }
    }

    #[test]
    fn observed_copy_and_unsupported_operands() {
        let operation = copy(ir::ObjectRef::EventSubject);
        let mut scope = Scope::default();
        assert!(copy_on_stack(&mut Lowering::default(), &mut scope, &operation).is_err());
        scope.subject_role = super::super::event_subject::Role::CastSpell;
        copy_on_stack(&mut Lowering::default(), &mut scope, &operation).unwrap();
        let program = scope.emitter.finish(ProgramKind::TriggerResolution);
        assert_eq!(program, vizier_content_magic::casualty::copy_program());
        // A copy without "you may choose new targets" keeps them (rule
        // 707.10), so the action takes no retarget offer.
        let mut same = copy(ir::ObjectRef::EventSubject);
        if let ir::Operation::CopyOnStack { targets, .. } = &mut same {
            *targets = ir::NewTargets::Same;
        }
        let mut scope = Scope {
            subject_role: super::super::event_subject::Role::CastSpell,
            ..Scope::default()
        };
        copy_on_stack(&mut Lowering::default(), &mut scope, &same).unwrap();
        let program = scope.emitter.finish(ProgramKind::TriggerResolution);
        let inputs = program
            .operations
            .iter()
            .find_map(|operation| {
                if let Operation::ApplyAction {
                    kind: ActionKind::CopyStackObject,
                    inputs,
                    ..
                } = operation
                {
                    Some(inputs.as_slice())
                } else {
                    None
                }
            })
            .expect("copy action");
        let [observed, _, retarget] = inputs else {
            panic!("{program:?}");
        };
        assert!(program.parameters.contains(observed), "{program:?}");
        assert!(
            program
                .operations
                .iter()
                .any(|operation| matches!(operation,
                Operation::ConstBool { out, value: false } if out == retarget)),
            "{program:?}"
        );
        let retargeted = |changed, count| {
            let mut operation = copy(ir::ObjectRef::EventSubject);
            if let ir::Operation::CopyOnStack { targets, times, .. } = &mut operation {
                *targets = changed;
                *times = ir::Expr::Constant(count);
            }
            let mut scope = Scope {
                subject_role: super::super::event_subject::Role::CastSpell,
                ..Scope::default()
            };
            copy_on_stack(&mut Lowering::default(), &mut scope, &operation)
                .map(|()| scope.emitter.finish(ProgramKind::TriggerResolution))
        };
        assert!(retargeted(ir::NewTargets::Must, 1).is_err());
        // One action makes one copy for each legal target (rule 707.10d).
        let program = retargeted(ir::NewTargets::EachLegal, 1).unwrap();
        assert!(
            program
                .operations
                .iter()
                .any(|operation| matches!(operation,
                Operation::ApplyAction { kind, .. }
                    if *kind == ActionKind::CopyStackObjectForEach)),
            "{program:?}"
        );
        assert!(retargeted(ir::NewTargets::EachLegal, 2).is_err());
        let mut unsupported_color = copy(ir::ObjectRef::Target {
            slot: ir::TargetSlot(0),
            index: 0,
        });
        if let ir::Operation::CopyOnStack { exceptions, .. } = &mut unsupported_color {
            exceptions.push(ir::CopyException::Colors {
                mode: ir::ChangeMode::Set,
                colors: ir::CopyColors::Listed(vec![ir::ManaColor::Chosen]),
            });
        }
        let mut target_scope = Scope::default();
        let target = target_scope.emitter.target(ValueType::Target);
        target_scope.bindings.bind_target(0, 0, target, false);
        target_scope.bindings.spell_targets.insert(target);
        assert!(
            copy_on_stack(
                &mut Lowering::default(),
                &mut target_scope,
                &unsupported_color,
            )
            .is_err()
        );
        let mut operation = copy(ir::ObjectRef::EventSubject);
        if let ir::Operation::CopyOnStack { times, .. } = &mut operation {
            *times = ir::Expr::Constant(2);
        }
        assert!(
            copy_on_stack(&mut Lowering::default(), &mut Scope::default(), &operation,).is_err()
        );
        // One action makes no more copies than its item bound.
        if let ir::Operation::CopyOnStack { times, .. } = &mut operation {
            *times = ir::Expr::Constant(i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) + 1);
        }
        let mut scope = Scope {
            subject_role: super::super::event_subject::Role::CastSpell,
            ..Scope::default()
        };
        assert!(copy_on_stack(&mut Lowering::default(), &mut scope, &operation).is_err());
    }

    #[test]
    fn entry_copy_compiles_through_node_path() {
        use super::super::{CompilePath, tests::probe_source};
        let grammar = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let mut source = probe_source(
            "Creature",
            "When this creature enters, copy target instant or sorcery spell. You may choose new targets for the copy.",
        );
        source.power = Some("2".into());
        source.toughness = Some("2".into());
        let (path, compiled) = grammar.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{:?}",
            grammar.audit_nodes(&source)
        );
        let card = compiled.unwrap();
        let ability = &card.abilities[0];
        assert_eq!(ability.spec.targets.len(), 1);
        assert!(ability.spec.trigger.is_some());
        assert_eq!(ability.program.kind, ProgramKind::Resolution);
        assert!(
            ability
                .program
                .required_capabilities
                .contains(&Capability::CoreAction(ActionKind::CopyTargetSpell))
        );
    }

    #[test]
    fn targeted_copy_compiles_through_node_path() {
        use super::super::{CompilePath, tests::probe_source};
        let grammar = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        for text in [
            "Copy target instant or sorcery spell. You may choose new targets for the copy.",
            "Copy target instant or sorcery spell, except that the copy is red. You may choose new targets for the copy.",
        ] {
            let source = probe_source("Instant", text);
            let (path, compiled) = grammar.compile_with_path(&source, &rules);
            assert_eq!(
                path,
                CompilePath::Node,
                "{text}: {:?}",
                grammar.audit_nodes(&source)
            );
            let card = compiled.unwrap();
            let ability = &card.abilities[0];
            assert!(ability.spec.effects.is_empty());
            assert_eq!(ability.spec.targets.len(), 1);
            assert!(
                ability
                    .program
                    .required_capabilities
                    .contains(&Capability::CoreAction(ActionKind::CopyTargetSpell))
            );
        }
    }
}

#[cfg(test)]
#[test]
fn optional_observed_copy_has_one_resolution_decision() {
    use super::{CompilePath, tests::probe_source};
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let text = "Whenever you cast an instant or sorcery spell, you may copy that spell. You may choose new targets for the copy.";
    let source = probe_source("Enchantment", text);
    let (path, result) = grammar.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        grammar.audit_nodes(&source)
    );
    let card = result.unwrap();
    let ability = &card.abilities[0];
    assert!(ability.trigger_optional);
    assert_eq!(
        ability.program,
        vizier_content_magic::casualty::copy_program()
    );
}

#[test]
fn qualified_ordinal_copy_compiles_and_keeps_trigger_metadata() {
    use super::CompilePath;
    use vizier_content_magic::SpellCastQualifier;
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (id, name, type_line, mana_cost, power, toughness, text, qualifier, optional) in [
        (
            "6629a48b-be9a-4636-8add-69d096a1ca7e",
            "Double Vision",
            "Enchantment",
            "{3}{R}{R}",
            None,
            None,
            "Whenever you cast your first instant or sorcery spell each turn, copy that spell. You may choose new targets for the copy.",
            SpellCastQualifier::InstantOrSorcery,
            false,
        ),
        (
            "36d6d6c0-721c-40c3-b81f-4f027fcf847e",
            "Owlin Spiralmancer",
            "Creature — Bird Wizard",
            "{3}{U}",
            Some("3"),
            Some("4"),
            "Flying, vigilance\nWhenever you cast your first spell with {X} in its mana cost each turn, you may copy it. You may choose new targets for the copy. (A copy of a permanent spell becomes a token.)",
            SpellCastQualifier::ManaCostContainsX,
            true,
        ),
    ] {
        let source: crate::CardSource = serde_json::from_value(serde_json::json!({"oracle_id":id,"name":name,"layout":"normal","mana_cost":mana_cost,"type_line":type_line,"power":power,"toughness":toughness,"oracle_text":text})).unwrap();
        let (path, compiled) = grammar.compile_with_path(&source, &rules);
        assert_eq!(
            path,
            CompilePath::Node,
            "{name}: {:?}",
            grammar.audit_nodes(&source)
        );
        let node = compiled.unwrap();
        let ability = node
            .abilities
            .iter()
            .find(|a| a.spec.trigger.is_some())
            .unwrap();
        let trigger = ability.spec.trigger.as_ref().unwrap();
        assert_eq!(
            trigger.observation_condition,
            Some(
                crate::TriggerObservationCondition::QualifiedSpellCastOrdinal {
                    qualifier,
                    ordinal: 1
                }
            )
        );
        assert_eq!(
            trigger.controller_scope,
            crate::TriggerControllerScope::SourceController
        );
        assert_eq!(trigger.object_filter, None);
        assert_eq!(ability.trigger_optional, optional);
        assert_eq!(
            ability.program,
            vizier_content_magic::casualty::copy_program()
        );
        let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&node)).unwrap();
        let catalog = crate::build_catalog(vec![node], &linked).unwrap();
        vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    }
}

#[cfg(test)]
#[test]
fn enigma_jewel_captures_the_activated_stack_ability() {
    use super::CompilePath;
    use vizier_rules::{ActionKind, Operation, ValueType};
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id":"c0d2bdd9-1e68-4d3a-83f8-ec2ba440a494",
        "name":"The Enigma Jewel // Locus of Enlightenment", "layout":"transform",
        "keywords":["Craft"],
        "card_faces":[
            {"name":"The Enigma Jewel", "mana_cost":"{U}", "type_line":"Legendary Artifact", "oracle_text":"The Enigma Jewel enters tapped.\n{T}: Add {C}{C}. Spend this mana only to activate abilities.\nCraft with four or more nonlands with activated abilities {8}{U} ({8}{U}, Exile this artifact, Exile the four or more from among other permanents you control and/or cards in your graveyard: Return this card transformed under its owner's control. Craft only as a sorcery.)"},
            {"name":"Locus of Enlightenment", "mana_cost":"", "type_line":"Legendary Artifact", "color_indicator":["U"], "oracle_text":"Locus of Enlightenment has each activated ability of the exiled cards used to craft it. You may activate each of those abilities only once each turn.\nWhenever you activate an ability that isn't a mana ability, copy it. You may choose new targets for the copy."}
        ]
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
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            ability.face_index == 1
                && ability.spec.trigger.as_ref().is_some_and(|trigger| {
                    trigger.event == crate::TriggerEventKind::AbilityActivated
                })
        })
        .unwrap();
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(
        ability.trigger_captures.as_deref(),
        Some([crate::TriggerCapture::ActivatedStackAbility].as_slice())
    );
    assert_eq!(
        trigger.controller_scope,
        crate::TriggerControllerScope::SourceController
    );
    assert_eq!(
        trigger.activation_kind_filter,
        crate::TriggerActivationKindFilter::NonMana
    );
    assert_eq!(
        ability
            .program
            .parameters
            .iter()
            .map(|p| p.value_type)
            .collect::<Vec<_>>(),
        [ValueType::Player, ValueType::Object]
    );
    assert!(matches!(ability.program.operations.as_slice(), [
        Operation::ConstInt { out: count, value: 1 },
        Operation::ApplyAction { kind: ActionKind::CopyStackObject, inputs, continuation_slot: Some(0), item_bound: 1 },
        Operation::Return,
    ] if inputs.as_slice() == [ability.program.parameters[1], *count]));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

#[cfg(test)]
#[test]
fn activated_stack_copy_refuses_unbound_or_incompatible_operands() {
    use super::{bindings::Scope, context::Lowering, event_subject::Role};
    let operation: ir::Operation =
        serde_json::from_value(serde_json::json!({"kind":"CopyOnStack","args":{
            "actor":{"kind":"One","args":{"kind":"AbilityController"}},
            "object":{"kind":"EventStackObject"},"card":null,"exceptions":[],
            "times":{"kind":"Constant","args":1},"targets":"May"
        }}))
        .unwrap();
    assert!(copy_on_stack(&mut Lowering::default(), &mut Scope::default(), &operation).is_err());
    let mut scope = Scope {
        subject_role: Role::ActivatedStackAbility,
        ..Scope::default()
    };
    copy_on_stack(&mut Lowering::default(), &mut scope, &operation).unwrap();
    assert!(scope.activated_stack_read);
    let mut changed = operation;
    if let ir::Operation::CopyOnStack { times, .. } = &mut changed {
        *times = ir::Expr::Constant(2);
    }
    let mut scope = Scope {
        subject_role: Role::ActivatedStackAbility,
        ..Scope::default()
    };
    assert!(copy_on_stack(&mut Lowering::default(), &mut scope, &changed).is_err());
}
