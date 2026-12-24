//! Copy exceptions describe copiable values (rule 707.9). A granted
//! trigger has its own source, target bindings and optional choice.
use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_content_magic::{EntryCopyChanges, EntryCopyPool, EntryCopyZone, EntryInput};
use vizier_rules::ObjectPredicate;

use super::super::{
    bindings::{Resolution, Scope},
    context::{Lowered, Lowering, NodeCapability},
    filter::{Filter, Input},
    frame::{NodeBody, NodeTriggered},
    group::{self, GroupKind, NodeGroup, NodePart, PartRole},
    objects, targets, tokens, trigger,
};
use super::{NodeAbility, NodeReplacement, PermanentType, entry_condition, modification};
use crate::{AbilityLinkRole, TargetSpecPredicate, TokenSpec, TriggerControllerScope, TriggerStep};

/// Lower the optional modification of this entry. The choice action selects
/// from the pool and already implements the option to decline.
pub(super) fn lower(
    lowering: &mut Lowering,
    instruction: &ir::Instruction,
    decider: &ir::PlayerRef,
    body: &ir::Program,
) -> Lowered<NodeAbility> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("no optional entry change but a plain copy"),
        )
    };
    if !matches!(decider, ir::PlayerRef::AbilityController) {
        return Err(refuse(lowering));
    }
    let Some((copy, rest)) = body.instructions.split_first() else {
        return Err(refuse(lowering));
    };
    let Some(ir::EventChange::Entry(ir::BattlefieldState::CopyOf {
        objects,
        exceptions,
        until,
    })) = modification(copy)
    else {
        return Err(refuse(lowering));
    };
    let mut changes = EntryCopyChanges::default();
    if let Some(duration) = until {
        if !matches!(duration, ir::Duration::EndOfTurn) {
            return Err(lowering.refuse(
                "Duration",
                duration,
                NodeCapability::Engine("no entry copy for this duration"),
            ));
        }
        changes.until_end_of_turn = true;
    }
    let ir::Instruction::Effect { result, .. } = copy else {
        return Err(refuse(lowering));
    };
    super::entry_copy_changes::read(lowering, &mut changes, result, rest)?;
    let pool = lower_pool(lowering, objects)?;
    let creatures = pool.zone == EntryCopyZone::Battlefield
        && pool.predicate
            == Some(ObjectPredicate::CardTypes(
                PermanentType::Creature.runtime_bit(),
            ));
    // The quoted trigger that grants itself again is a linked ability of
    // the card, not an ability of the exception definition.
    if creatures
        && changes == EntryCopyChanges::default()
        && let [
            ir::CopyException::KeepColors,
            ir::CopyException::AddAbilities(added),
        ] = exceptions.as_slice()
    {
        let [ability] = added.as_slice() else {
            return Err(refuse(lowering));
        };
        let retained =
            lowering.field("exceptions", |lowering| retained_trigger(lowering, ability))?;
        return Ok(linked(
            entry(&pool, false, true, &changes, Vec::new()),
            retained,
        ));
    }
    let definitions = listed_exceptions(lowering, instruction, exceptions)?;
    Ok(entry(&pool, true, false, &changes, definitions))
}

/// An optional copy that is offered only while a condition holds. `None` is
/// another kind of conditional entry.
pub(super) fn conditional(
    lowering: &mut Lowering,
    instruction: &ir::Instruction,
) -> Option<Lowered<NodeAbility>> {
    let ir::Instruction::If {
        condition,
        then,
        otherwise,
    } = instruction
    else {
        return None;
    };
    let [instruction @ ir::Instruction::Optional { decider, body }] = then.instructions.as_slice()
    else {
        return None;
    };
    if !otherwise.instructions.is_empty() {
        return None;
    }
    Some(under(lowering, condition, instruction, decider, body))
}

fn under(
    lowering: &mut Lowering,
    condition: &ir::Condition,
    instruction: &ir::Instruction,
    decider: &ir::PlayerRef,
    body: &ir::Program,
) -> Lowered<NodeAbility> {
    let program = lowering.field("condition", |lowering| {
        entry_condition::program(lowering, condition, false)
    })?;
    let entry = lowering.field("then", |lowering| {
        lower(lowering, instruction, decider, body)
    })?;
    // The retained trigger is a second ability of the same entry.
    let NodeAbility::Replacement(entry) = entry else {
        return Err(lowering.refuse(
            "Instruction",
            instruction,
            NodeCapability::Engine("no conditional entry copy that keeps its ability"),
        ));
    };
    Ok(group::printed_parts(vec![NodePart {
        condition: Some(program),
        ..group::part(NodeAbility::Replacement(entry), PartRole::Printed)
    }]))
}

/// The objects that can be copied: a zone and the shared object predicate.
fn lower_pool(lowering: &mut Lowering, objects: &ir::ObjectSet) -> Lowered<EntryCopyPool> {
    let refuse = |lowering: &mut Lowering, capability: &'static str| {
        lowering.refuse("ObjectSet", objects, NodeCapability::Engine(capability))
    };
    let ir::ObjectSet::Zone {
        kind,
        scope: zone,
        filter,
    } = objects
    else {
        return Err(refuse(lowering, "no entry copy from these objects"));
    };
    // The whole zone, or one player's part of it.
    let graveyard = if let ir::ZoneScope::Shared(ir::EventZone::Graveyard) = zone {
        Some(None)
    } else if let ir::ZoneScope::Players {
        zone: ir::EventZone::Graveyard,
        players,
    } = zone
    {
        Some(Some(players))
    } else {
        None
    };
    let mut scope = Scope::default();
    let (place, lowered) = if let Some(players) = graveyard {
        let place = if matches!(players, None | Some(ir::PlayerSet::All)) {
            EntryCopyZone::Graveyards
        } else if matches!(
            players,
            Some(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        ) {
            EntryCopyZone::ControllerGraveyard
        } else {
            return Err(refuse(lowering, "no entry copy from these graveyards"));
        };
        if !matches!(kind, ir::ObjectKind::Card | ir::ObjectKind::Any) {
            return Err(refuse(lowering, "no entry copy from these objects"));
        }
        let lowered = lowering.field("filter", |lowering| {
            objects::graveyard_filter(lowering, &mut scope, filter)
        })?;
        (place, lowered)
    } else {
        let lowered = objects::zone_filter(lowering, &mut scope, zone, kind, filter)?;
        (EntryCopyZone::Battlefield, lowered)
    };
    let Filter {
        predicate,
        inputs,
        zone: named_zone,
    } = lowered;
    if named_zone.is_some() {
        return Err(refuse(lowering, "no entry copy from these objects"));
    }
    // The choice is made as the permanent enters, when no program value
    // exists.
    let inputs = inputs
        .into_iter()
        .map(|input| match input {
            Input::Controller => Ok(EntryInput::Controller),
            Input::Subtype(name) => Ok(EntryInput::Subtype(name)),
            Input::Source
            | Input::Register(_)
            | Input::ChosenX
            | Input::Counted(_)
            | Input::SourceSuccessor
            | Input::DefendingPlayer
            | Input::ActivePlayer
            | Input::EventObject(_)
            | Input::EventPlayer => Err(refuse(
                lowering,
                "no entry copy filter that reads the source or a result",
            )),
        })
        .gather::<Lowered<Vec<_>>>()?;
    let no_aura = predicate.as_ref().is_some_and(|predicate| {
        tokens::copy::object_admits_no_aura(predicate, &|input, name| {
            matches!(inputs.get(usize::from(input)),
                Some(EntryInput::Subtype(subtype)) if subtype == name)
        })
    });
    // An entering Aura copy needs a host choice (rule 303.4f), which the
    // engine does not offer. The pool of all enchantments was admitted
    // before this check and stays admitted.
    let all_enchantments = place == EntryCopyZone::Battlefield
        && predicate
            == Some(ObjectPredicate::CardTypes(
                PermanentType::Enchantment.runtime_bit(),
            ));
    if !no_aura && !all_enchantments {
        return Err(refuse(lowering, "copy host"));
    }
    Ok(EntryCopyPool {
        zone: place,
        predicate,
        inputs,
    })
}

/// The exceptions as the changes of one definition, lowered by the owner of
/// token copy exceptions.
fn listed_exceptions(
    lowering: &mut Lowering,
    instruction: &ir::Instruction,
    exceptions: &[ir::CopyException],
) -> Lowered<Vec<TokenSpec>> {
    if exceptions.is_empty() {
        return Ok(Vec::new());
    }
    let definition = lowering.field("exceptions", |lowering| {
        tokens::copy::exception_definition(lowering, "Instruction", instruction, exceptions)
    })?;
    Ok(vec![definition])
}

fn entry(
    pool: &EntryCopyPool,
    copy_colors: bool,
    retain: bool,
    changes: &EntryCopyChanges,
    tokens: Vec<TokenSpec>,
) -> NodeAbility {
    NodeAbility::Replacement(NodeReplacement {
        program: pool.program(copy_colors, retain, changes),
        counter_keyword: None,
        entry_subtype: None,
        tokens,
    })
}

fn linked(entry: NodeAbility, retained: NodeAbility) -> NodeAbility {
    let mut primary = NodePart::new(
        entry,
        "replacement.enters_as_copy_except_color_with_retained_recopy",
        "copy.enter_as_copy_with_exceptions",
    );
    primary.role = PartRole::Linked(AbilityLinkRole::LinkedReference);
    let mut companion = NodePart::new(
        retained,
        "trigger.upkeep_become_copy_except_color_with_retained_recopy",
        "copy.upkeep_recopy_with_exceptions",
    );
    companion.role = PartRole::Linked(AbilityLinkRole::Pair);
    NodeAbility::Group(Box::new(NodeGroup {
        kind: GroupKind::Conditional,
        keyword: "",
        listed: false,
        declaration: None,
        parts: vec![primary, companion],
        catalog: None,
    }))
}

/// The catalog can retain one definition, granted by the entry choice.
/// Bind its event and announcement independently of the entering object.
fn retained_trigger(lowering: &mut Lowering, ability: &ir::Ability) -> Lowered<NodeAbility> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "Ability",
            ability,
            NodeCapability::Engine("no retained ability but these triggers on an entry copy"),
        )
    };
    let ir::Ability::Triggered {
        announcement,
        event,
        intervening_if: None,
        limits: ir::TriggerLimits {
            per_turn: None,
            total: None,
        },
        body,
    } = ability
    else {
        return Err(refuse(lowering));
    };
    let observer = lowering.field("event", |lowering| trigger::lower_event(lowering, event))?;
    if !matches!(event, ir::EventSpec::Turn { .. })
        || observer.spec.step != Some(TriggerStep::Upkeep)
        || observer.spec.controller_scope != TriggerControllerScope::SourceController
        || observer.captures.is_some()
        || !observer.alternatives.is_empty()
    {
        return Err(refuse(lowering));
    }
    let mut scope = Scope {
        resolution: Resolution::Triggered,
        ..Scope::default()
    };
    let targets = lowering.field("announcement", |lowering| {
        targets::lower_announcement(lowering, &mut scope, announcement, false)
    })?;
    if targets
        != [crate::ability_spec::one(
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
        )]
    {
        return Err(refuse(lowering));
    }
    let mut resolution =
        lowering.field("body", |lowering| optional_copy(lowering, &mut scope, body))?;
    resolution.targets = targets;
    Ok(NodeAbility::Triggered(Box::new(NodeTriggered {
        condition: None,
        trigger: observer,
        body: resolution,
        zones: None,
    })))
}

/// The copy action owns the decision. The target was already announced
/// when the ability went on the stack (rules 603.3d and 603.5).
fn optional_copy(
    lowering: &mut Lowering,
    scope: &mut Scope,
    body: &ir::Program,
) -> Lowered<NodeBody> {
    let [
        ir::Instruction::Optional {
            decider: ir::PlayerRef::AbilityController,
            body: optional,
        },
    ] = body.instructions.as_slice()
    else {
        return Err(lowering.refuse(
            "Program",
            body,
            NodeCapability::Engine("no optional copy program of this form"),
        ));
    };
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::CreateContinuousEffect {
                    source: ir::ObjectRef::Source,
                    affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
                    changes,
                    duration: ir::Duration::Indefinite,
                    evaluation: ir::EffectEvaluation::Snapshot,
                },
            ..
        },
    ] = optional.instructions.as_slice()
    else {
        return Err(lowering.refuse(
            "Program",
            optional,
            NodeCapability::Engine("no optional copy that changes another object"),
        ));
    };
    let [
        ir::Change::CopyOf {
            object: object @ ir::ObjectRef::Target { .. },
            exceptions,
        },
    ] = changes.as_slice()
    else {
        return Err(lowering.refuse(
            "Program",
            optional,
            NodeCapability::Engine(
                "no optional copy of an object that is not announced or observed",
            ),
        ));
    };
    let target = objects::lower_object(lowering, scope, object)?;
    let program = crate::compiler_copy::lower_upkeep_recopy();
    if program.parameters != [target]
        || !matches!(
            exceptions.as_slice(),
            [
                ir::CopyException::KeepColors,
                ir::CopyException::AddCurrentAbility
            ]
        )
    {
        return Err(lowering.refuse(
            "Change",
            &changes[0],
            NodeCapability::Engine("no copy that keeps these exceptions"),
        ));
    }
    Ok(NodeBody::from_program(program))
}
