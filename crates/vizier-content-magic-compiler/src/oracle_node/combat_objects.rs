//! Relations in a combat are directional. A creature blocking the source
//! is not necessarily a creature the source blocks (509.1, 509.4).
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    Capability, IterationAuthority, MAXIMUM_BOUNDED_ITEMS as MAX, ObjectRelationKind as Relation,
    Operation, Register, SelectorKind, ValueType,
};

use super::{
    bindings::Scope,
    context::{Lowered, Lowering, NodeCapability},
    filter,
    objects::{self, Objects},
};

/// Separate the one relation that supplies the candidates from the
/// ordinary predicates that must still hold for each creature.
fn split(set: &ir::ObjectSet) -> Option<(Relation, &ir::ObjectRef, ir::ObjectFilter)> {
    use ir::ObjectFilter::{AllOf, AnyOf, BlockedByObject, BlockingObject};
    let AllOf(terms) = set.battlefield_filter()? else {
        return None;
    };
    for (i, term) in terms.iter().enumerate() {
        let (relation, subject) = if let BlockingObject(subject) = term {
            (Relation::CurrentBlockers, subject)
        } else if let AnyOf(roles) = term
            && let [
                BlockedByObject(ir::ObjectRef::Source),
                BlockingObject(subject @ ir::ObjectRef::Source),
            ]
            | [
                BlockingObject(subject @ ir::ObjectRef::Source),
                BlockedByObject(ir::ObjectRef::Source),
            ] = roles.as_slice()
        {
            (Relation::CombatOpponent, subject)
        } else {
            continue;
        };
        let mut rest = terms.clone();
        rest.remove(i);
        return Some((relation, subject, AllOf(rest)));
    }
    None
}

fn related(scope: &mut Scope, subject: Register, relation: Relation) -> Register {
    let tag = scope.emitter.constant(relation.runtime_tag());
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.push(Operation::Select {
        out,
        selector: SelectorKind::RelatedObjectsOfObject,
        inputs: vec![subject, tag],
        maximum: MAX,
    });
    out
}

fn filtered(
    lowering: &mut Lowering,
    scope: &mut Scope,
    subject: Register,
    relation: Relation,
    predicate: &ir::ObjectFilter,
) -> Lowered<Objects> {
    let candidates = related(scope, subject, relation);
    let filter = lowering.field("filter", |lowering| {
        filter::lower_performed(lowering, scope, predicate)
    })?;
    let members = objects::select_matching(lowering, scope, candidates, MAX, filter)?;
    Ok(Objects::Set(members, MAX))
}

/// The rest of a filter on the permanents that the defending player of the
/// source controls. The grammar names that player as the player of the zone
/// or as a controller in the filter. `None` is another set.
pub(super) fn defender_pool(
    zone: &ir::ZoneScope,
    filter: &ir::ObjectFilter,
) -> Option<ir::ObjectFilter> {
    let of_source = |player: &ir::PlayerRef| {
        matches!(
            player,
            ir::PlayerRef::DefendingPlayerOf(attacker)
                if matches!(attacker.as_ref(), ir::ObjectRef::Source)
        )
    };
    if let ir::ZoneScope::Players {
        players: ir::PlayerSet::One(player),
        zone: ir::EventZone::Battlefield,
    } = zone
    {
        return of_source(player).then(|| filter.clone());
    }
    if !matches!(zone, ir::ZoneScope::Shared(ir::EventZone::Battlefield)) {
        return None;
    }
    let controlled = |part: &ir::ObjectFilter| {
        matches!(
            part,
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(player)) if of_source(player)
        )
    };
    if controlled(filter) {
        return Some(ir::ObjectFilter::Any);
    }
    let ir::ObjectFilter::AllOf(parts) = filter else {
        return None;
    };
    let rest: Vec<_> = parts
        .iter()
        .filter(|part| !controlled(part))
        .cloned()
        .collect();
    (rest.len() + 1 == parts.len()).then_some(ir::ObjectFilter::AllOf(rest))
}

/// "Defending player controls": a relation of the attacking source names the
/// candidates. The condition has tested that the source attacks (rule 508.5).
pub(super) fn defender_permanents(
    lowering: &mut Lowering,
    scope: &mut Scope,
    zone: &ir::ZoneScope,
    kind: &ir::ObjectKind,
    filter: &ir::ObjectFilter,
) -> Option<Lowered<Register>> {
    if !scope.defending_player_tested {
        return None;
    }
    let rest = defender_pool(zone, filter)?;
    Some((|| -> Lowered<Register> {
        let source = scope.source_object().ok_or_else(|| {
            lowering.refuse(
                "ZoneScope",
                zone,
                NodeCapability::Engine("the source as an object in this frame"),
            )
        })?;
        let candidates = related(scope, source, Relation::DefendingPlayerPermanents);
        let shared = ir::ZoneScope::Shared(ir::EventZone::Battlefield);
        let filter = objects::zone_filter(lowering, scope, &shared, kind, &rest)?;
        objects::select_matching(lowering, scope, candidates, MAX, filter)
    })())
}

/// A count of what is attached to the permanent that the source is attached
/// to: "two or more Equipment are attached to it" on an Equipment.
pub(super) fn counts_host_attachments(set: &ir::ObjectSet) -> bool {
    matches!(
        split_matching(set),
        Some((Relation::Attachments, ir::ObjectRef::AttachedTo(_), _))
    )
}

/// The same separation where the relation is a filter over a set of
/// permanents: "creatures blocking it", "Equipment attached to it".
fn split_matching(set: &ir::ObjectSet) -> Option<(Relation, &ir::ObjectRef, ir::ObjectFilter)> {
    let ir::ObjectSet::Matching { objects, filter } = set else {
        return None;
    };
    let pool = objects.battlefield_filter()?;
    let (relation, subject) = if let ir::ObjectFilter::BlockingObject(subject) = filter {
        (Relation::CurrentBlockers, subject)
    } else if let ir::ObjectFilter::AttachedTo(host) = filter
        && let ir::ObjectFilter::SameObject(subject) = host.as_ref()
    {
        (Relation::Attachments, subject)
    } else {
        return None;
    };
    Some((relation, subject, pool.clone()))
}

pub(super) fn source(
    lowering: &mut Lowering,
    scope: &mut Scope,
    set: &ir::ObjectSet,
) -> Option<Lowered<Objects>> {
    // A live condition reads the relation as it is now. A resolving
    // ability could need the relation of a departed source.
    let relation = if scope.live_condition {
        split_matching(set).or_else(|| split(set))
    } else {
        split(set)
    };
    let (relation, subject, predicate) = relation?;
    // The host of the source is read as it is now, so only a live condition
    // counts what is attached to it.
    if let ir::ObjectRef::AttachedTo(attachment) = subject
        && relation == Relation::Attachments
        && scope.live_condition
    {
        let host = super::attachment::attached_host_object(lowering, scope, subject, attachment);
        return Some(host.and_then(|host| filtered(lowering, scope, host, relation, &predicate)));
    }
    let ir::ObjectRef::Source = subject else {
        return None;
    };
    // Combat opponents can be read from a source's departure snapshot.
    // A live-only current-blockers query never uses that snapshot.
    let subject = if relation == Relation::CombatOpponent {
        scope.bindings.source_characteristics(&mut scope.emitter)?
    } else {
        scope.source_object()?
    };
    Some(filtered(lowering, scope, subject, relation, &predicate))
}

/// An attachment can have zero or one host. Read its last known link
/// after sacrifice, then query the host's *current* blockers. An absent
/// host leaves the effect with no objects to destroy (608.2h).
pub(super) fn attached(
    lowering: &mut Lowering,
    scope: &mut Scope,
    set: &ir::ObjectSet,
    emit: impl FnOnce(&mut Scope, Objects),
) -> Option<Lowered<()>> {
    let (relation, ir::ObjectRef::AttachedToCurrentOrLastKnown(attachment), predicate) =
        split(set)?
    else {
        return None;
    };
    if !matches!(attachment.as_ref(), ir::ObjectRef::Source)
        || scope.extent != super::bindings::Extent::Whole
    {
        return None;
    }
    let source = scope.bindings.source_characteristics(&mut scope.emitter)?;
    let collection = related(scope, source, Relation::Attachment);
    let item = scope.emitter.register(ValueType::Object);
    scope.emitter.open_block();
    let result =
        filtered(lowering, scope, item, relation, &predicate).map(|objects| emit(scope, objects));
    let operations = scope.emitter.close_block();
    scope.emitter.push(Operation::ForEach {
        collection,
        item,
        maximum: MAX,
        authority: IterationAuthority::FiniteCollection,
        operations,
    });
    Some(result)
}

/// Combat choices have no scalar bindings. The exchange or the optional
/// reassignment must own the entire continuation.
pub(super) fn check_targets(
    lowering: &mut Lowering,
    scope: &Scope,
    program: &ir::Program,
) -> Lowered<()> {
    if let Some(state) = scope.bindings.combat_targets
        && (state != super::targets::CombatTargets::Resolved || !scope.emitter.is_sole_program())
    {
        return Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("incomplete combat assignment"),
        ));
    }
    Ok(())
}

fn emit_assignment(scope: &mut Scope, exchange: bool) -> bool {
    scope.ability();
    if !scope.emitter.emit_sole_program(
        crate::compiler_combat_assignment::reassign_combat_blocks_program(exchange),
    ) {
        return false;
    }
    scope.bindings.combat_targets = Some(super::targets::CombatTargets::Resolved);
    true
}

/// Removal happens even if the controller declines the subsequent block.
/// The action also retains the history needed for unblocking (rule 509.1h).
pub(super) fn remove_blocker(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
) -> Lowered<()> {
    use super::targets::CombatTargets;
    if scope.bindings.combat_targets != Some(CombatTargets::Defender)
        || !super::targets::first_local_target(object)
        || scope.extent != super::bindings::Extent::Step
        || !scope.emitter.body_is_empty()
    {
        return Err(lowering.refuse(
            "ObjectRef",
            object,
            NodeCapability::Engine("creature that another creature attacks or blocks"),
        ));
    }
    scope.bindings.combat_targets = Some(CombatTargets::Removed);
    Ok(())
}

/// Remove the source and undo the blocked status of attackers for which it
/// was the sole blocker this combat. The history selector is evaluated while
/// the source is still available, as in the deployed combat program.
pub(super) fn remove_source_unblocking(
    lowering: &mut Lowering,
    scope: &mut Scope,
    object: &ir::ObjectRef,
) -> Lowered<()> {
    if !matches!(object, ir::ObjectRef::Source)
        || scope.resolution != super::bindings::Resolution::Triggered
        || !scope.source_event
    {
        return Err(lowering.refuse(
            "ObjectRef",
            object,
            NodeCapability::Binding("blocking source"),
        ));
    }
    let source = scope.source_object().ok_or_else(|| {
        lowering.refuse(
            "ObjectRef",
            object,
            NodeCapability::Binding("blocking source"),
        )
    })?;
    let opponents = related(scope, source, Relation::CombatOpponent);
    let only = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::Select {
        out: only,
        selector: SelectorKind::ObjectsInSetBlockedOnlyByObjectThisCombat,
        inputs: vec![opponents, source],
        maximum: MAX,
    });
    let source_set = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::AsObjectSet {
        out: source_set,
        input: source,
    });
    for (membership, objects, bound) in [
        (vizier_rules::CombatMembershipKind::Remove, source_set, 1),
        (
            vizier_rules::CombatMembershipKind::BecomeUnblocked,
            only,
            MAX,
        ),
    ] {
        let change = scope.emitter.register(ValueType::CombatMembership);
        scope.emitter.push(Operation::ConstCombatMembership {
            out: change,
            value: membership,
        });
        super::operation::apply(
            scope,
            vizier_rules::ActionKind::ChangeCombatMembership,
            vec![change, objects],
            bound,
        );
    }
    Ok(())
}

pub(super) fn optional_block(
    scope: &mut Scope,
    decider: &ir::PlayerRef,
    body: &ir::Program,
) -> bool {
    use ir::ObjectFilter as F;
    use oracle_ir_grammar::model::mtg_types::CardType;
    if !scope.final_step
        || !matches!(decider, ir::PlayerRef::AbilityController)
        || scope.bindings.combat_targets != Some(super::targets::CombatTargets::Removed)
    {
        return false;
    }
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::ChangeCombat {
                    change: ir::CombatChange::Block { blocker, attackers },
                },
            ..
        },
    ] = body.instructions.as_slice()
    else {
        return false;
    };
    let Some(F::AllOf(filters)) = attackers.battlefield_filter() else {
        return false;
    };
    super::targets::first_local_target(blocker)
        && matches!(
            filters.as_slice(),
            [F::CardType(CardType::Creature), F::Attacking]
                | [F::Attacking, F::CardType(CardType::Creature)]
        )
        && emit_assignment(scope, false)
}

/// Both indices must refer to the same announced pair. The runtime
/// rechecks combat legality and capacity for both assignments together.
pub(super) fn change_combat(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    change: &ir::CombatChange,
) -> Lowered<()> {
    use super::targets::CombatTargets;
    if let ir::CombatChange::Reselect {
        objects,
        players_only: false,
        ..
    } = change
    {
        return reselect(lowering, scope, objects);
    }
    let ir::CombatChange::SwapBlocks {
        first:
            ir::ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0,
            },
        second:
            ir::ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 1,
            },
        attacking,
    } = change
    else {
        return Err(lowering.refuse("Operation", operation, unsupported_change(change)));
    };
    let expected = if *attacking {
        CombatTargets::Attackers
    } else {
        CombatTargets::Blockers
    };
    if scope.bindings.combat_targets == Some(expected)
        && scope.final_step
        && emit_assignment(scope, true)
    {
        return Ok(());
    }
    Err(lowering.refuse(
        "Operation",
        operation,
        NodeCapability::Binding("combat target pair"),
    ))
}

/// Keeping the present defender is a legal answer, so "you may" adds no
/// question (rule 508.7).
fn reselect(lowering: &mut Lowering, scope: &mut Scope, set: &ir::ObjectSet) -> Lowered<()> {
    let attackers = lowering.field("objects", |lowering| {
        super::objects::lower_objects(lowering, scope, set)
    })?;
    let (objects, bound) = attackers.into_set(scope);
    let change = scope.emitter.register(ValueType::CombatMembership);
    scope.emitter.push(Operation::ConstCombatMembership {
        out: change,
        value: vizier_rules::CombatMembershipKind::Reselect,
    });
    super::operation::apply(
        scope,
        vizier_rules::ActionKind::ChangeCombatMembership,
        vec![change, objects],
        bound,
    );
    Ok(())
}

/// What the engine lacks for a combat change that no owner lowers.
fn unsupported_change(change: &ir::CombatChange) -> NodeCapability {
    NodeCapability::Engine(match change {
        ir::CombatChange::Reselect { .. } => {
            "new defender for an attacking creature chosen at resolution"
        }
        ir::CombatChange::AssignAttack { .. } => "new defender given to an attacking creature",
        ir::CombatChange::Block { .. } => "block assigned by a resolving ability",
        ir::CombatChange::SwapBlocks { .. } => {
            "block swap of creatures other than one announced pair"
        }
        ir::CombatChange::OnlyAttackers { .. } => "attack limited to chosen creatures",
        ir::CombatChange::OnlyBlockers(..) => "block limited to chosen creatures",
    })
}

#[test]
fn combat_relations_keep_direction_and_the_departed_source() {
    use super::tests::probe_source;
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    for (text, relation) in [
        (
            "Whenever this creature becomes blocked, it gets -2/-1 until end of turn for each creature blocking it beyond the first.",
            Relation::CurrentBlockers,
        ),
        (
            "At end of combat, gain control of all creatures blocking this creature for as long as you control this creature.",
            Relation::CurrentBlockers,
        ),
        (
            "At end of combat, destroy all creatures blocking or blocked by this creature.",
            Relation::CombatOpponent,
        ),
        (
            "When this creature dies, destroy all creatures blocking or blocked by it. They can't be regenerated.",
            Relation::CombatOpponent,
        ),
    ] {
        let mut card = probe_source("Creature", text);
        card.power = Some("1".into());
        card.toughness = Some("1".into());
        let (path, result) = compiler.compile_with_path(&card, &rules);
        assert_eq!(
            path,
            super::CompilePath::Node,
            "{text}: {:?}",
            compiler.audit_nodes(&card)
        );
        let node = result.unwrap();
        let ability = &node.abilities[0];
        assert!(ability.spec.effects.is_empty());
        assert!(ability.program.operations.windows(2).any(|ops|matches!(ops,[
            Operation::ConstInt{out,value},Operation::Select{selector:SelectorKind::RelatedObjectsOfObject,inputs,..}
        ] if *value==relation.runtime_tag() && inputs[1]==*out)), "{text}");
    }
}

#[test]
fn combat_targetss_require_distinct_members_of_the_same_role() {
    use super::{
        bindings::{Resolution, Scope},
        context::Lowering,
        targets,
    };
    let mut target:ir::TargetSpec = serde_json::from_value(serde_json::json!({
        "chooser":null,"constraints":[{"CommonProperty":"Controllers"}],
        "count":{"Exactly":{"args":2,"kind":"Constant"}},"distribute":null,
        "filter":{"kind":"AllOf","args":[{"kind":"Blocking"},{"kind":"CardType","args":"Creature"},
            {"kind":"ControlledBy","args":{"kind":"OpponentsOf","args":{"kind":"AbilityController"}}}]},
        "kind":{"Object":{"kind":"Permanent","zones":["Battlefield"]}},"players":null,"slot":0
    })).unwrap();
    let mut scope = Scope {
        resolution: Resolution::Activated,
        final_step: true,
        ..Scope::default()
    };
    let mut lowering = Lowering::default();
    let announcement = ir::Announcement {
        modes: None,
        targets: vec![target.clone()],
    };
    targets::lower_announcement(&mut lowering, &mut scope, &announcement, false).unwrap();
    assert_eq!(
        scope.bindings.combat_targets,
        Some(targets::CombatTargets::Blockers)
    );
    for (index, attacking) in [(0, false), (1, true), (2, false)] {
        let operation = ir::Operation::ChangeCombat {
            change: ir::CombatChange::SwapBlocks {
                first: ir::ObjectRef::Target {
                    slot: ir::TargetSlot(0),
                    index: 0,
                },
                second: ir::ObjectRef::Target {
                    slot: ir::TargetSlot(0),
                    index,
                },
                attacking,
            },
        };
        assert!(super::operation::lower_operation(&mut lowering, &mut scope, &operation).is_err());
    }
    target.constraints.clear();
    let mut unbound = Scope {
        resolution: Resolution::Activated,
        ..Scope::default()
    };
    let announcement = ir::Announcement {
        modes: None,
        targets: vec![target],
    };
    let _ = targets::lower_announcement(&mut lowering, &mut unbound, &announcement, false);
    assert!(unbound.bindings.combat_targets.is_none());
}
