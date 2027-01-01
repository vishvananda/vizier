//! The opposite creature in a declared block pair (509.3a, 509.3d).

use super::bindings::Scope;
use super::context::{Lowering, NodeCapability};
use super::{filter, targets, vocabulary};
use crate::compiler_triggers::{color_predicate, creature_excluding_black};
use crate::{
    PermanentType, TargetSpecControllerRelation, TargetSpecPredicate, TriggerEventKind,
    TriggerSpec, TriggerSubject,
};
use vizier_content_magic::TargetObjectDomain;

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SubType},
};

/// A creature in either role, observed independently of the source. Only
/// the other member is tested against the counterpart predicate. A relative
/// power operand must name the subject of this direction of the event.
pub(super) fn battlefield_observation(
    role: TriggerSubject,
    objects: &ir::ObjectFilter,
    others: &ir::ObjectFilter,
) -> Option<TriggerSpec> {
    if !matches!(objects, ir::ObjectFilter::CardType(CardType::Creature)) {
        return None;
    }
    let lesser_power_only = filter::creature_power_below(others, |object| {
        matches!(
            (role, object),
            (
                TriggerSubject::CombatBlocker,
                ir::ObjectRef::BlockPair(ir::BlockRole::Blocker)
            ) | (
                TriggerSubject::CombatAttacker,
                ir::ObjectRef::BlockPair(ir::BlockRole::Attacker)
            )
        )
    });
    let subject = if role == TriggerSubject::CombatBlocker {
        TriggerSubject::EachBlockingCreature { lesser_power_only }
    } else if role == TriggerSubject::CombatAttacker {
        TriggerSubject::EachBlockedAttacker { lesser_power_only }
    } else {
        return None;
    };
    let mut pair = super::trigger::spec(TriggerEventKind::CombatBlock, subject);
    pair.object_filter = Some(if lesser_power_only {
        TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
    } else {
        counterpart(others)?
    });
    Some(pair)
}

/// The same filter in both directions observes one event per pair.
/// Unequal filters stay separate and cannot share the other creature.
pub(crate) fn observation(
    parent: &ir::EventSpec,
    attached_creature: bool,
    other: &mut dyn FnMut(&ir::ObjectFilter) -> Option<TargetSpecPredicate>,
) -> Option<(TriggerEventKind, TriggerSubject, TargetSpecPredicate)> {
    if let ir::EventSpec::AnyOf(events) = parent {
        let [left, right] = events.as_slice() else {
            return None;
        };
        // Both directions of another test are two events of one source,
        // which the merge of those events states.
        // "A creature with deathtouch blocks or becomes blocked by this
        // creature" has no second reading as two events of one source, so
        // any counterpart that the collector can ask is taken there.
        let mut side = |event: &ir::EventSpec| {
            if reversed(left) && reversed(right) {
                block_pair(event, other)
            } else {
                block_pair(event, &mut counterpart)
            }
        };
        let (left_subject, left_filter, left_blocks) = side(left)?;
        let (right_subject, right_filter, right_blocks) = side(right)?;
        if left_subject != right_subject
            || left_filter != right_filter
            || left_blocks == right_blocks
        {
            return None;
        }
        let subject = if left_subject {
            attached_creature.then_some(TriggerSubject::AttachedObject)?
        } else {
            TriggerSubject::Any
        };
        Some((TriggerEventKind::CombatBlock, subject, left_filter))
    } else {
        let (attached, filter, blocks) = block_pair(parent, other)?;
        // The collector of an attached creature tells "blocks" from both
        // directions by the event kind, and "becomes blocked by" by the
        // subject.
        if attached {
            let (kind, subject) = if blocks {
                (
                    TriggerEventKind::CreatureBlocks,
                    TriggerSubject::AttachedObject,
                )
            } else {
                (
                    TriggerEventKind::CombatBlock,
                    TriggerSubject::AttachedAttacker,
                )
            };
            return attached_creature.then_some((kind, subject, filter));
        }
        let subject = if blocks {
            TriggerSubject::CombatBlocker
        } else {
            TriggerSubject::CombatAttacker
        };
        Some((TriggerEventKind::CombatBlock, subject, filter))
    }
}

/// The deployed created subscription observes both directions of the same
/// source/creature pair, once for each declared pair.
pub(super) fn created_source_creature_pair(event: &ir::EventSpec) -> bool {
    matches!(event, ir::EventSpec::AnyOf(_))
        && observation(event, false, &mut counterpart)
            == Some((
                TriggerEventKind::CombatBlock,
                TriggerSubject::Any,
                TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
            ))
}

/// Whether the pair names the source as the other creature of its filter.
fn reversed(event: &ir::EventSpec) -> bool {
    matches!(event, ir::EventSpec::Pair { objects, others, .. }
        if !matches!(objects, ir::ObjectFilter::SameObject(_))
            && matches!(others, ir::ObjectFilter::SameObject(ir::ObjectRef::Source)))
}

/// "Blocks or becomes blocked by" one kind of creature is one observer of
/// both sides of a pair: no creature is on both sides of one (rules 509.3a
/// and 509.3d). The frame then holds the other creature of the pair.
pub(super) fn sides(mut specs: Vec<TriggerSpec>) -> Vec<TriggerSpec> {
    let [first, second] = specs.as_slice() else {
        return specs;
    };
    let sides = matches!(
        (first.subject, second.subject),
        (
            TriggerSubject::CombatBlocker,
            TriggerSubject::CombatAttacker
        ) | (
            TriggerSubject::CombatAttacker,
            TriggerSubject::CombatBlocker
        )
    );
    let mut same = second.clone();
    same.subject = first.subject;
    if sides && first.event == TriggerEventKind::CombatBlock && *first == same {
        specs.truncate(1);
        specs[0].subject = TriggerSubject::Any;
    }
    specs
}

fn block_pair(
    event: &ir::EventSpec,
    other: &mut dyn FnMut(&ir::ObjectFilter) -> Option<TargetSpecPredicate>,
) -> Option<(bool, TargetSpecPredicate, bool)> {
    let ir::EventSpec::Pair {
        event,
        objects,
        others,
    } = event
    else {
        return None;
    };
    let blocks = if matches!(event, ir::PairEvent::Blocks) {
        true
    } else if matches!(event, ir::PairEvent::BecomesBlockedBy) {
        false
    } else {
        return None;
    };
    // "A creature blocks this creature" is this creature becoming blocked by
    // that one (rule 509.3d): the observer is on the source's side.
    let (subject, others, blocks) = if let ir::ObjectFilter::SameObject(subject) = objects {
        (subject, others, blocks)
    } else if let ir::ObjectFilter::SameObject(source @ ir::ObjectRef::Source) = others {
        (source, objects, !blocks)
    } else {
        return None;
    };
    let attached = if matches!(subject, ir::ObjectRef::Source) {
        false
    } else if matches!(subject, ir::ObjectRef::AttachedTo(object) if matches!(object.as_ref(), ir::ObjectRef::Source))
    {
        true
    } else {
        return None;
    };
    Some((attached, other(others)?, blocks))
}

/// The test of the other creature: a form of the trigger vocabulary, or else
/// the shared object predicate, which the collector asks about that creature
/// (rules 509.3a and 509.3d).
pub(super) fn described_counterpart(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
) -> Option<TargetSpecPredicate> {
    if let Some(named) = counterpart(filter) {
        return Some(named);
    }
    lowering.trial(|lowering| {
        // The collector gives no source and runs before the block commits.
        let reads = filter::Reads {
            names: true,
            ..filter::Reads::default()
        };
        let lowered = filter::lower_reading(lowering, &mut Scope::default(), reads, filter)?;
        let described = lowered
            .predicate
            .as_ref()
            .is_some_and(|predicate| !super::group_trigger::reads_block_state(predicate))
            // A subtype operand needs no source and no frame.
            && lowered
                .inputs
                .iter()
                .all(|input| matches!(input, filter::Input::Subtype(_)));
        described
            .then(|| targets::matching(TargetObjectDomain::Permanent, lowered))
            .flatten()
            .map(|(_, predicate)| predicate)
            .ok_or_else(|| {
                lowering.refuse(
                    "ObjectFilter",
                    filter,
                    NodeCapability::Slot("block counterpart"),
                )
            })
    })
}

pub(super) fn counterpart(filter: &ir::ObjectFilter) -> Option<TargetSpecPredicate> {
    use TargetSpecPredicate as Predicate;
    use ir::ObjectFilter::{AllOf, AnyOf, CardType as Type, Color, Not, Property, Subtype};
    if matches!(filter, Type(CardType::Creature)) {
        return Some(Predicate::PermanentTypes(vec![PermanentType::Creature]));
    }
    if let Subtype(kind) = filter {
        return vocabulary::permanent_subtype_name(kind)
            .map(|name| Predicate::PermanentSubtype(name.to_owned()));
    }
    let AllOf(filters) = filter else {
        return None;
    };
    let ([Type(CardType::Creature), qualifier] | [qualifier, Type(CardType::Creature)]) =
        filters.as_slice()
    else {
        return None;
    };
    if let ir::ObjectFilter::Condition(condition) = qualifier
        && let Some(ir::EventSpec::Damage(damage)) =
            super::turn_history::history_at_least_one(condition)
        && matches!(damage.source_kind, ir::ObjectKind::Any)
        && matches!(damage.sources, ir::ObjectFilter::Any)
        && matches!(
            damage.recipients,
            ir::DamageRecipients::Objects(ir::ObjectFilter::SameObject(ir::ObjectRef::Candidate))
        )
        && matches!(damage.kind, ir::DamageKind::Any)
        && matches!(damage.grouping, ir::DamageGrouping::SourceRecipient)
        && matches!(damage.subject, ir::DamageSubject::Recipient)
    {
        return Some(Predicate::CreatureDealtDamageThisTurn);
    }
    if let Not(excluded) = qualifier {
        if matches!(excluded.as_ref(), Subtype(SubType::Wall)) {
            return Some(Predicate::PermanentWithoutSubtype("Wall".to_owned()));
        }
        if matches!(excluded.as_ref(), Color(ir::ManaColor::Black)) {
            return Some(creature_excluding_black());
        }
    }
    if let Color(value) = qualifier {
        return Some(color_predicate(vec![vocabulary::fixed_color(value)?]));
    }
    if let AnyOf(colors) = qualifier
        && colors.len() > 1
    {
        // Preserve color operand order for rendering.
        let colors = colors
            .iter()
            .map(|filter| {
                let Color(color) = filter else {
                    return None;
                };
                vocabulary::fixed_color(color)
            })
            .collect::<Option<Vec<_>>>()?;
        return Some(color_predicate(colors));
    }
    if let Property {
        property: ir::Property::Toughness,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::LessOrEqual,
                value: ir::Expr::Constant(maximum),
            },
    } = qualifier
        && *maximum > 0
    {
        return Some(Predicate::CreatureToughnessAtMost {
            maximum: *maximum,
            controller: TargetSpecControllerRelation::Any,
        });
    }
    None
}

pub(super) fn opposite(subject: TriggerSubject, role: &ir::BlockRole) -> bool {
    matches!(
        (subject, role),
        (_, ir::BlockRole::Other)
            | (
                TriggerSubject::CombatAttacker
                    | TriggerSubject::AttachedAttacker
                    | TriggerSubject::EachBlockedAttacker { .. },
                ir::BlockRole::Blocker
            )
            | (
                TriggerSubject::CombatBlocker | TriggerSubject::EachBlockingCreature { .. },
                ir::BlockRole::Attacker
            )
    )
}

/// The block pair supplies the attacker. Capture that object once and use
/// its controller for the schedule. Only the linked rule lasts for a turn.
pub(super) fn schedule_attack_restriction(
    scope: &mut super::bindings::Scope,
    subject: &ir::ObjectRef,
    player: &ir::PlayerRef,
) -> bool {
    use super::{bindings::Extent, group, trigger};
    use vizier_rules::{
        CapturedRuleKind, DurationKind, ProgramKind, ScheduleBoundaryKind, ScheduleStep, ValueType,
    };
    let ir::ObjectRef::BlockPair(affected) = subject else {
        return false;
    };
    let ir::PlayerRef::ControllerOf(controlled) = player else {
        return false;
    };
    let ir::ObjectRef::BlockPair(owner) = controlled.as_ref() else {
        return false;
    };
    let Some(blocker @ TriggerSubject::CombatBlocker) = scope.pair else {
        return false;
    };
    if !opposite(blocker, affected)
        || !opposite(blocker, owner)
        || scope.extent != Extent::Whole
        || scope.scheduled.is_some()
        || scope.pair_object.is_some()
        || !scope.emitter.program_is_empty()
    {
        return false;
    }
    let other = scope.emitter.parameter(ValueType::Object);
    scope.ability();
    let boundary = ScheduleBoundaryKind::any(ScheduleStep::Upkeep);
    if !scope
        .emitter
        .emit_sole_program(crate::compiler_schedule::scheduled_rule_program(boundary))
    {
        return false;
    }
    scope.pair_object = Some(other);
    let mut later = Scope::default();
    let target = later.emitter.parameter(ValueType::Target);
    later.emitter.begin_body();
    super::continuous::apply_rule(
        &mut later,
        CapturedRuleKind::CantAttack,
        target,
        DurationKind::UntilEndOfTurn,
    );
    let mut spec = trigger::spec(crate::TriggerEventKind::BecomesBlocking, blocker);
    spec.object_filter = Some(TargetSpecPredicate::PermanentTypes(vec![
        PermanentType::Creature,
    ]));
    let child = group::triggered(
        spec,
        vec![crate::AbilityZone::Battlefield],
        later.emitter.finish(ProgramKind::TriggerResolution),
    );
    scope.scheduled = Some(Box::new(group::part(child, group::PartRole::Scheduled)));
    true
}

#[test]
fn battlefield_pair_programs_and_templates_survive_catalog_round_trip() {
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (text, subject, expected_objects) in [
        (
            "Whenever a creature blocks a black or red creature, the blocking creature gets +1/+1 until end of turn.",
            TriggerSubject::EachBlockingCreature {
                lesser_power_only: false,
            },
            3,
        ),
        (
            "Whenever a creature becomes blocked by a creature with lesser power, destroy the blocking creature.",
            TriggerSubject::EachBlockedAttacker {
                lesser_power_only: true,
            },
            1,
        ),
        (
            "Whenever a creature blocks a creature with lesser power, destroy the attacking creature.",
            TriggerSubject::EachBlockingCreature {
                lesser_power_only: true,
            },
            1,
        ),
    ] {
        let source = super::tests::probe_source("Enchantment", text);
        let (path, outcome) = compiler.compile_with_path(&source, &rules);
        assert_eq!(path, super::CompilePath::Node, "{text}");
        let bytes =
            crate::artifact::encode_structured_fixture_artifact(vec![outcome.unwrap()], &rules)
                .unwrap();
        let pack = crate::load_cardpack(&bytes).unwrap();
        let ability = pack.catalog.abilities.iter().next().unwrap();
        assert!(ability.targets.is_empty());
        let trigger = ability.trigger.as_ref().unwrap();
        assert_eq!(trigger.subject, subject);
        assert_eq!(trigger.event, TriggerEventKind::CombatBlock);
        assert!(trigger.condition_program.is_none());
        assert!(trigger.intervening_condition.is_none());
        if expected_objects == 3 {
            assert_eq!(trigger.captures, [crate::TriggerCapture::BlockPairMembers]);
        } else {
            assert!(trigger.captures.is_empty());
        }
        let program = pack
            .catalog
            .program(ability.programs.resolution.unwrap())
            .unwrap();
        assert_eq!(
            program
                .parameters
                .iter()
                .filter(|p| p.value_type == vizier_rules::ValueType::Object)
                .count(),
            expected_objects
        );
        let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert_eq!(rendered.plain_text(&pack.catalog).unwrap(), text);
    }
}

#[test]
fn relative_power_requires_the_correct_pair_member() {
    let creature = ir::ObjectFilter::CardType(CardType::Creature);
    for (role, member, wrong, expected) in [
        (
            TriggerSubject::CombatAttacker,
            ir::BlockRole::Attacker,
            ir::BlockRole::Blocker,
            TriggerSubject::EachBlockedAttacker {
                lesser_power_only: true,
            },
        ),
        (
            TriggerSubject::CombatBlocker,
            ir::BlockRole::Blocker,
            ir::BlockRole::Attacker,
            TriggerSubject::EachBlockingCreature {
                lesser_power_only: true,
            },
        ),
    ] {
        let below = |member| {
            ir::ObjectFilter::AllOf(vec![
                creature.clone(),
                ir::ObjectFilter::Property {
                    property: ir::Property::Power,
                    test: ir::NumberTest::Compare {
                        comparison: ir::Comparison::Less,
                        value: ir::Expr::ObjectProperty {
                            object: ir::ObjectRef::BlockPair(member),
                            property: ir::Property::Power,
                            information: ir::Information::CurrentOrLastKnown,
                        },
                    },
                },
            ])
        };
        let spec = battlefield_observation(role, &creature, &below(member)).unwrap();
        assert_eq!(spec.subject, expected);
        assert_eq!(spec.event, TriggerEventKind::CombatBlock);
        assert!(spec.intervening_condition.is_none());
        assert!(battlefield_observation(role, &creature, &below(wrong)).is_none());
        assert!(battlefield_observation(role, &ir::ObjectFilter::Any, &creature).is_none());
        assert!(battlefield_observation(TriggerSubject::Any, &creature, &creature).is_none());
    }
}

#[test]
fn subject_and_opposite_have_distinct_observer_parameters() {
    let mut scope = Scope {
        pair: Some(TriggerSubject::EachBlockingCreature {
            lesser_power_only: false,
        }),
        ..Scope::default()
    };
    let read = super::object_refs::pair_object;
    let attacker = read(&mut scope, &ir::BlockRole::Attacker).unwrap();
    assert_eq!(scope.pair_object, Some(attacker));
    assert_eq!(scope.pair_members, None);
    let blocker = read(&mut scope, &ir::BlockRole::Blocker).unwrap();
    assert_eq!(scope.pair_members.unwrap()[1], blocker);
    assert_ne!(blocker, attacker);
    assert_eq!(read(&mut scope, &ir::BlockRole::Other), Some(attacker));
    assert_eq!(read(&mut scope, &ir::BlockRole::Blocker), Some(blocker));
    assert_eq!(read(&mut Scope::default(), &ir::BlockRole::Blocker), None);
}

#[test]
fn next_turn_restriction_binds_the_other_combatant() {
    use super::CompilePath;
    use vizier_rules::{ActionKind, Operation};
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source = super::tests::probe_source(
        "Creature — Wall",
        "Whenever this creature blocks a creature, that creature can't attack during its controller's next turn.",
    );
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    assert_eq!(
        path,
        CompilePath::Node,
        "{:?}",
        compiler.audit_nodes(&source)
    );
    let card = result.unwrap();
    let [parent, child] = card.abilities.as_slice() else {
        panic!("block trigger and scheduled rule")
    };
    assert_eq!(
        parent.link.as_ref().unwrap().group,
        child.link.as_ref().unwrap().group
    );
    assert!(
        matches!(parent.program.operations.as_slice(),[Operation::Capture{value,..},Operation::ConstScheduleBoundary{out,..},Operation::ApplyAction{kind:ActionKind::ProgramForObjectControllerSchedule,inputs,..},Operation::Return] if inputs[2]==*value && inputs[1]==*out)
    );
    assert!(child.program.operations.iter().any(|op| matches!(
        op,
        Operation::ConstCapturedRule {
            value: vizier_rules::CapturedRuleKind::CantAttack,
            ..
        }
    )));
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();

    let mut scope = super::bindings::Scope {
        pair: Some(TriggerSubject::CombatBlocker),
        ..Default::default()
    };
    let other = ir::ObjectRef::BlockPair(ir::BlockRole::Other);
    for player in [
        ir::PlayerRef::AbilityController,
        ir::PlayerRef::ControllerOf(Box::new(ir::ObjectRef::Source)),
        ir::PlayerRef::ControllerOf(Box::new(ir::ObjectRef::BlockPair(ir::BlockRole::Blocker))),
    ] {
        assert!(!schedule_attack_restriction(&mut scope, &other, &player));
    }
}
