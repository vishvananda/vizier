//! The static abilities whose printed rule needs a form of its own, and the
//! rule changes of one permanent (rules 604.1 and 611.3a).

use super::super::context::{Host, Lowered, Lowering, NodeCapability};
use super::super::emit::Emitter;
use super::super::rule_change::{self, Rule};
use super::{
    Affected, Change, NodeStatic, PermanentType, StaticPermanentSelector, TYPE, lower_affected,
    lower_change, selected_contribution, source_contribution,
};
use crate::EffectSpec;
use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use oracle_ir_grammar::model::mtg_types::CardType;
use vizier_rules::{Operation, ProgramKind, RestrictionKind};

/// `None` leaves the ability to the owners of its other forms.
pub(super) fn form(
    lowering: &mut Lowering,
    kind: &ir::StaticKind,
    affected: &ir::EffectSubjects,
    changes: &[ir::Change],
    host: Option<PermanentType>,
) -> Option<Lowered<super::super::NodeAbility>> {
    if lowering.zones.is_none()
        && !lowering.guards.conditional
        && matches!(kind, ir::StaticKind::Ordinary)
        && matches!(
            affected,
            ir::EffectSubjects::Objects(ir::ObjectSet::AnyZone(ir::ObjectFilter::SameObject(
                ir::ObjectRef::Source
            )))
        )
        && matches!(
            changes,
            [ir::Change::Rule(ir::RuleChange::Unique(
                ir::UniqueObjectRule::CountersFollowBetweenZones
            ))]
        )
    {
        let node = NodeStatic {
            contribution: None,
            effects: Vec::new(),
            program: crate::compiler_effects::constant_restriction_program(
                Vec::new(),
                RestrictionKind::CountersFollowBetweenZones,
            ),
            zones: Some(vec![crate::AbilityZone::Any]),
            grant: None,
            additional_costs: Vec::new(),
            event_body: None,
        };
        return Some(Ok(super::super::NodeAbility::Static(node)));
    }
    // This rule changes lethal-damage evaluation for the selected creatures.
    // The ordinary selector remains live and includes the source itself.
    if matches!(kind, ir::StaticKind::Ordinary)
        && matches!(
            changes,
            [ir::Change::Rule(ir::RuleChange::Unique(
                ir::UniqueObjectRule::LethalDamageUsesPower
            ))]
        )
    {
        let exact = matches!(affected,
            ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter: ir::ObjectFilter::AllOf(parts),
            }) if parts.len() == 2
                && parts.iter().any(|part| matches!(part, ir::ObjectFilter::CardType(CardType::Creature)))
                && parts.iter().any(|part| matches!(part, ir::ObjectFilter::ControlledBy(
                    ir::PlayerSet::One(ir::PlayerRef::AbilityController)
                )))
        );
        if !exact {
            return Some(Err(lowering.refuse(
                "EffectSubjects",
                affected,
                NodeCapability::Slot("lethal damage subject"),
            )));
        }
        return Some(
            lower_affected(lowering, affected, host, changes).and_then(|subject| {
                let Affected::Selector(selector) = subject else {
                    return Err(lowering.refuse(
                        "EffectSubjects",
                        affected,
                        NodeCapability::Slot("lethal damage subject"),
                    ));
                };
                let program = crate::compiler_effects::constant_restriction_program(
                    Vec::new(),
                    RestrictionKind::LethalDamageUsesPower,
                );
                let node = selected_contribution(*selector, program, Vec::new(), false);
                super::selection::admit(lowering, ("EffectSubjects", affected), &node)?;
                Ok(super::super::NodeAbility::Static(node))
            }),
        );
    }
    // The source remains on the battlefield; the restriction describes
    // spells on the stack controlled by that source's controller.
    if matches!(kind, ir::StaticKind::Ordinary)
        && let ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Stack),
            kind: ir::ObjectKind::Spell,
            filter,
        }) = affected
        && !matches!(filter, ir::ObjectFilter::SameObject(ir::ObjectRef::Source))
        && changes
            .iter()
            .all(|change| matches!(change, ir::Change::Rule(..) | ir::Change::SpellCost(..)))
    {
        if let [ir::Change::Rule(ir::RuleChange::Prohibit(ir::ObjectAction::Cast))] = changes {
            return Some(
                rule_change::prohibition::spells_cant_be_cast(lowering, affected, filter)
                    .map(super::super::library_access::restriction),
            );
        }
        return Some(stack_restriction(lowering, affected, filter, changes));
    }
    if matches!(kind, ir::StaticKind::Ordinary)
        && let ir::EffectSubjects::Objects(objects) = affected
        && let [
            ir::Change::Rule(ir::RuleChange::CombatCost {
                action,
                payer,
                cost,
            }),
        ] = changes
        && matches!(cost.parts.as_slice(), [ir::CostPart::Sacrifice { .. }])
    {
        return Some(
            super::super::combat_cost::lower(lowering, objects, action, payer, cost)
                .and_then(|program| combat_cost_recipient(lowering, affected, host, program)),
        );
    }
    // "Cards in graveyards can't be the targets of spells or abilities" is a
    // rule of the game, not of one card of a selector (rule 115.4).
    if matches!(kind, ir::StaticKind::Ordinary)
        && matches!(
            affected,
            ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Players {
                    zone: ir::EventZone::Graveyard,
                    players: ir::PlayerSet::All,
                },
                kind: ir::ObjectKind::Card,
                filter: ir::ObjectFilter::Any,
            })
        )
        && matches!(
            changes,
            [ir::Change::Rule(ir::RuleChange::Prohibit(
                ir::ObjectAction::BeTargeted(ir::ObjectFilter::Any)
            ))]
        )
    {
        let mut emitter = Emitter::default();
        emitter.push(Operation::EmitProhibition {
            act: vizier_rules::ProhibitedAct::TargetedInGraveyards,
            predicate: None,
            inputs: Vec::new(),
        });
        return Some(Ok(super::super::library_access::restriction(
            emitter.finish(ProgramKind::ContinuousContribution),
        )));
    }
    // "Permanents can't phase in" binds permanents that are phased out, which
    // no selector of the battlefield reads, so the rule is of its source.
    if matches!(kind, ir::StaticKind::Ordinary)
        && matches!(
            affected,
            ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                kind: ir::ObjectKind::Permanent,
                filter: ir::ObjectFilter::Any,
            })
        )
        && matches!(
            changes,
            [ir::Change::Rule(ir::RuleChange::Prohibit(
                ir::ObjectAction::PhaseIn
            ))]
        )
    {
        return Some(Ok(super::super::library_access::restriction(
            crate::compiler_effects::constant_restriction_program(
                Vec::new(),
                RestrictionKind::CantPhaseIn,
            ),
        )));
    }
    // Enchant checks eligibility when targeting. The attack exception
    // independently follows the current attached creature (rules 303.4, 702.3).
    if let Some(Host::CreatureSubtype(subtype)) = lowering.host
        && matches!(kind, ir::StaticKind::Ordinary)
        && matches!(affected, ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::AttachedTo(source))) if matches!(source.as_ref(), ir::ObjectRef::Source))
        && matches!(
            changes,
            [ir::Change::Rule(ir::RuleChange::AttackException {
                ignore: ir::AttackCheck::Defender,
                defenders: ir::AttackDefenders::Any,
            })]
        )
    {
        let mut selector = crate::compiler_static::attached_selector(PermanentType::Creature);
        selector.subtypes.push(subtype.to_owned());
        let program = crate::compiler_effects::constant_restriction_program(
            Vec::new(),
            RestrictionKind::CanAttackAsThoughNoDefender,
        );
        return Some(Ok(super::super::NodeAbility::Static(
            selected_contribution(selector, program, Vec::new(), false),
        )));
    }
    None
}

/// "Your commander costs {1} less to cast for each time it's been cast from
/// the command zone this game."
fn commander_reduction(filter: &ir::ObjectFilter, modifier: &ir::SpellCostModifier) -> bool {
    let ir::SpellCostModifier::Reduce { reductions, .. } = modifier else {
        return false;
    };
    let [each] = reductions.as_slice() else {
        return false;
    };
    super::super::vocabulary::own_commander(filter)
        && each.color.is_none()
        && matches!(
            super::super::values::object_property::command_casts_of(&each.amount),
            Some(ir::ObjectRef::Affected)
        )
}

fn stack_restriction(
    lowering: &mut Lowering,
    affected: &ir::EffectSubjects,
    filter: &ir::ObjectFilter,
    changes: &[ir::Change],
) -> Lowered<super::super::NodeAbility> {
    if matches!(filter, ir::ObjectFilter::Any)
        && lowering.battlefield_only()
        && let [ir::Change::SpellCost(ir::SpellCostModifier::Increase(cost))] = changes
        && super::super::cost::repeated_swamp_sacrifice(cost)
            == Some(super::super::cost::SwampSacrificeCount::AffectedManaCost)
    {
        return Ok(super::super::library_access::restriction(
            crate::compiler_effects::constant_restriction_program(
                Vec::new(),
                RestrictionKind::SpellSacrificeSwampPerBlackManaSymbol,
            ),
        ));
    }
    let valid_filter = if let ir::ObjectFilter::AllOf(parts) = filter {
        parts.len() == 2
            && parts.iter().any(|part| {
                matches!(
                    part,
                    ir::ObjectFilter::CardType(
                        oracle_ir_grammar::model::mtg_types::CardType::Creature
                    )
                )
            })
            && parts.iter().any(|part| {
                matches!(
                    part,
                    ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                        ir::PlayerRef::AbilityController
                    ))
                )
            })
    } else {
        false
    };
    // A cost change that names its spells has the meaning of the player rule
    // that names them for every caster (rule 601.2f), so one owner lowers
    // both.
    if let [ir::Change::SpellCost(modifier)] = changes
        && lowering.battlefield_only()
    {
        if commander_reduction(filter, modifier) {
            return Ok(super::super::library_access::restriction(
                crate::compiler_effects::constant_restriction_program(
                    Vec::new(),
                    RestrictionKind::CommanderSpellCostReductionPerCast,
                ),
            ));
        }
        // `EmitSpellCostAdjustment` holds one constant amount.
        if counted_cost(modifier) {
            if let Some(node) = rule_change::counted_stack_adjustment(lowering, filter, modifier) {
                return Ok(node);
            }
            return Err(lowering.refuse(
                "SpellCostModifier",
                modifier,
                NodeCapability::Engine("counted amount of a spell cost change"),
            ));
        }
        let (casters, spells) =
            opponent_casters(filter).unwrap_or_else(|| (ir::PlayerSet::All, filter.clone()));
        return rule_change::spell_cost(lowering, &casters, &spells, modifier)
            .map(super::super::library_access::restriction);
    }
    let lowered = lowering.each("changes", changes, lower_change)?;
    if valid_filter && matches!(lowered.as_slice(), [Change::Rule(Rule::Uncounterable)]) {
        let program = crate::compiler_effects::constant_restriction_program(
            Vec::new(),
            RestrictionKind::ControllerCreatureSpellsCantBeCountered,
        );
        return Ok(super::super::library_access::restriction(program));
    }
    // A description of spells is a prohibition over the shared predicate,
    // which a copy of a spell satisfies as a cast spell does (rule 707.10).
    if matches!(lowered.as_slice(), [Change::Rule(Rule::Uncounterable)])
        && let Some(program) = lowering.trial(|lowering| {
            rule_change::prohibition::spells_cant_be_countered(lowering, affected, filter)
        })
    {
        return Ok(super::super::library_access::restriction(program));
    }
    let capability = if matches!(lowered.as_slice(), [Change::Rule(Rule::Uncounterable)]) {
        NodeCapability::Engine("counter prohibition of a spell description")
    } else {
        NodeCapability::Slot("static stack recipients")
    };
    Err(lowering.refuse("ObjectSet", affected, capability))
}
/// "Spells your opponents cast ...": the casters that the description names
/// and the description without them.
fn opponent_casters(filter: &ir::ObjectFilter) -> Option<(ir::PlayerSet, ir::ObjectFilter)> {
    let ir::ObjectFilter::AllOf(parts) = filter else {
        return None;
    };
    let mut casters = None;
    let mut rest = Vec::new();
    for part in parts {
        if let ir::ObjectFilter::Cast {
            by: Some(by @ ir::PlayerSet::OpponentsOf(player)),
            from: None,
        } = part
            && matches!(player, ir::PlayerRef::AbilityController)
            && casters.is_none()
        {
            casters = Some(by.clone());
        } else {
            rest.push(part.clone());
        }
    }
    let spells = if rest.len() == 1 {
        rest.pop()?
    } else {
        ir::ObjectFilter::AllOf(rest)
    };
    Some((casters?, spells))
}

/// Whether the game gives the amount of a cost change.
pub(in crate::oracle_node) fn counted_cost(modifier: &ir::SpellCostModifier) -> bool {
    match modifier {
        ir::SpellCostModifier::Reduce { reductions, .. } => reductions
            .iter()
            .any(|reduction| !matches!(reduction.amount, ir::Expr::Constant(_))),
        ir::SpellCostModifier::Increase(cost) => cost.parts.iter().any(|part| {
            matches!(part, ir::CostPart::Repeated { times, .. }
                if !matches!(times, ir::Expr::Constant(_)))
        }),
        ir::SpellCostModifier::Minimum(_)
        | ir::SpellCostModifier::Alternate { .. }
        | ir::SpellCostModifier::PayToReduce { .. }
        | ir::SpellCostModifier::Scaled { .. }
        | ir::SpellCostModifier::AlternateDuring { .. }
        | ir::SpellCostModifier::OptionalAdditional { .. } => false,
    }
}

fn combat_cost_recipient(
    lowering: &mut Lowering,
    affected: &ir::EffectSubjects,
    host: Option<PermanentType>,
    program: vizier_rules::Program,
) -> Lowered<super::super::NodeAbility> {
    match lower_affected(lowering, affected, host, &[])? {
        // Combat costs are read from selected static contributions.
        // A self restriction still needs a source selector.
        Affected::Source => Ok(super::super::NodeAbility::Static(source_contribution(
            program,
            Vec::new(),
            false,
        ))),
        Affected::Selector(selector) => {
            let node = selected_contribution(*selector, program, Vec::new(), false);
            super::selection::admit(lowering, ("EffectSubjects", affected), &node)?;
            Ok(super::super::NodeAbility::Static(node))
        }
        Affected::SourceSpell
        | Affected::CastSpell(_)
        | Affected::PreviousAttack
        | Affected::FirstLandType
        | Affected::CreaturePowerBelowSource
        | Affected::LandwalkCreatures => Err(lowering.refuse(
            "EffectSubjects",
            affected,
            NodeCapability::Slot("attack cost subject"),
        )),
    }
}

/// "Planeswalkers you control with zero loyalty aren't put into your
/// graveyard" (rule 704.5i). The check of loyalty reads one rule of the
/// controller of the source, so no other set of permanents has this form.
pub(super) fn keeps_zero_loyalty<'a>(
    affected: &ir::EffectSubjects,
    changes: &'a [ir::Change],
) -> Option<(NodeStatic, &'a [ir::Change])> {
    let ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(parts),
    }) = affected
    else {
        return None;
    };
    let [
        ir::Change::Rule(ir::RuleChange::Unique(ir::UniqueObjectRule::SurvivesZeroLoyalty)),
        others @ ..,
    ] = changes
    else {
        return None;
    };
    let [
        ir::ObjectFilter::CardType(CardType::Planeswalker),
        ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
    ] = parts.as_slice()
    else {
        return None;
    };
    let rule = NodeStatic {
        contribution: None,
        effects: Vec::new(),
        program: crate::compiler_effects::constant_restriction_program(
            Vec::new(),
            vizier_rules::RestrictionKind::ControllerPlaneswalkersKeepZeroLoyalty,
        ),
        zones: None,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    };
    Some((rule, others))
}

/// "Islands don't untap during their controllers' untap steps": the
/// permanents of the battlefield that a filter names (rule 502.3). The
/// catalog names the permanents in the restriction, not in a selector, so
/// this ability does not go through the selector of its affected set.
pub(super) fn battlefield_untap(
    lowering: &mut Lowering,
    kind: &ir::StaticKind,
    affected: &ir::EffectSubjects,
    changes: &[ir::Change],
) -> Option<Lowered<NodeStatic>> {
    let ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter,
    }) = affected
    else {
        return None;
    };
    let [change @ ir::Change::Rule(rule @ ir::RuleChange::UntapStep { .. })] = changes else {
        return None;
    };
    // A permission is a rule of each selected permanent, not of the step.
    if super::super::untap_share::rule(affected, change).is_some() {
        return None;
    }
    if !matches!(kind, ir::StaticKind::Ordinary) {
        return Some(Err(lowering.field("kind", |lowering| {
            lowering.refuse(
                "StaticKind",
                kind,
                NodeCapability::Slot("untap restriction kind"),
            )
        })));
    }
    let rule = lowering.field("changes", |lowering| {
        lowering.field("Rule", |lowering| rule_change::lower(lowering, rule))
    });
    // A filter that no closed subject holds is a prohibition over the shared
    // predicate.
    if matches!(rule, Ok(Rule::DoesNotUntap))
        && lowering
            .trial(|lowering| rule_change::battlefield_untap(lowering, filter))
            .is_none()
        && let Some(program) =
            lowering.trial(|lowering| rule_change::described_untap(lowering, filter))
    {
        return Some(Ok(NodeStatic {
            contribution: None,
            effects: Vec::new(),
            program,
            zones: None,
            grant: None,
            additional_costs: Vec::new(),
            event_body: None,
        }));
    }
    let permanents = lowering.field("affected", |lowering| {
        lowering.field("Objects", |lowering| {
            lowering.field("Zone", |lowering| {
                lowering.field("filter", |lowering| {
                    rule_change::battlefield_untap(lowering, filter)
                })
            })
        })
    });
    let rule = match rule {
        Ok(Rule::DoesNotUntap) => Ok(()),
        Ok(rule) => Err(lowering.refuse(
            TYPE,
            affected,
            NodeCapability::Slot(if matches!(rule, Rule::MayChooseNotToUntap) {
                "untap restriction option"
            } else {
                "untap restriction rule"
            }),
        )),
        Err(refused) => Err(refused),
    };
    let ((subject, restriction, values), ()) = match (permanents, rule) {
        (Ok(permanents), Ok(())) => (permanents, ()),
        (Err(refused), _) | (_, Err(refused)) => return Some(Err(refused)),
    };
    let mut emitter = Emitter::default();
    let inputs = values
        .into_iter()
        .map(|value| emitter.constant(value))
        .gather();
    emitter.push(Operation::EmitRestriction {
        kind: restriction,
        inputs,
    });
    Some(Ok(NodeStatic {
        contribution: None,
        effects: vec![EffectSpec::StaticUntapRestriction(subject)],
        program: emitter.finish(ProgramKind::ContinuousContribution),
        zones: None,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    }))
}

pub(super) fn attached_rules(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    selector: StaticPermanentSelector,
    changes: &[Change],
) -> Lowered<NodeStatic> {
    let refuse = |lowering: &mut Lowering, slot: &'static str| {
        lowering.refuse(TYPE, ability, NodeCapability::Slot(slot))
    };
    if changes.iter().any(|change| {
        matches!(
            change,
            Change::Rule(
                Rule::TargetingBySpell
                    | Rule::BlockableOnlyByArtifactOrColor(..)
                    | Rule::TargetingByAbilityOf(..)
                    | Rule::AuraAttachment { .. }
                    | Rule::CantGainControlByOthers
            )
        )
    }) {
        if changes.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
            return Err(refuse(lowering, "attached rule combination"));
        }
        let mut effects = Vec::new();
        let mut keywords = Vec::new();
        for change in changes {
            let effect = match change {
                Change::Pump(power, toughness)
                    if selector.permanent_types == [PermanentType::Creature] =>
                {
                    Some(crate::StaticPermanentEffect::ModifyPowerToughness {
                        power: *power,
                        toughness: *toughness,
                    })
                }
                Change::Keyword(keyword) => {
                    keywords.push(*keyword);
                    Some(crate::StaticPermanentEffect::GrantKeyword(*keyword))
                }
                Change::Rule(rule) => rule.attached_effect(),
                Change::Pump(..)
                | Change::CountPump(..)
                | Change::CountBase(_)
                | Change::ManaValueBase
                | Change::CounterBase(_)
                | Change::RemoveKeyword(..)
                | Change::ExemptProtection(..)
                | Change::ProtectionMulticolored
                | Change::Characteristic(_)
                | Change::Grant(..)
                | Change::Subtypes(..)
                | Change::EntryColor
                | Change::SecondLandType
                | Change::EntryLandType
                | Change::Colors(_)
                | Change::Replace(_)
                | Change::Gain(_)
                | Change::Control(_)
                | Change::BlockedBy(_) => None,
            };
            effects.push(effect.ok_or_else(|| refuse(lowering, "attached rule combination"))?);
        }
        let program =
            crate::compiler_static_selected::static_selected_permanent_effects_program(&effects);
        return Ok(selected_contribution(selector, program, keywords, false));
    }
    if selector.permanent_types == [PermanentType::Creature]
        && matches!(changes, [Change::Rule(Rule::IgnoreSummoningSickness)])
    {
        return Ok(selected_contribution(
            selector,
            crate::compiler_effects::constant_restriction_program(
                Vec::new(),
                RestrictionKind::CanAttackAsThoughHaste,
            ),
            Vec::new(),
            false,
        ));
    }
    // A static ability with several changes reaches this owner once for each.
    let [Change::Rule(rule)] = changes else {
        return Err(refuse(lowering, "attached rule combination"));
    };
    rule_change::attached_contribution(*rule, &selector).ok_or_else(|| {
        lowering.refuse(
            TYPE,
            ability,
            NodeCapability::Engine("rule that an attached permanent cannot hold"),
        )
    })
}

pub(super) fn equipment_capacity(
    lowering: &Lowering,
    ability: &ir::Ability,
) -> Option<super::super::NodeAbility> {
    // This restriction is supported only as one ordinary, printed source rule.
    if lowering.origin == super::super::context::AbilityOrigin::Printed
        && !lowering.guards.conditional
        && lowering.zones.is_none()
        && let ir::Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)),
            changes,
        } = ability
        && let [ir::Change::Rule(rule)] = changes.as_slice()
        && rule_change::block_capacity_per_equipment(rule)
    {
        let mut emitter = Emitter::default();
        Rule::BlockCapacityPerEquipment.emit(&mut emitter);
        return Some(super::super::library_access::restriction(
            emitter.finish(ProgramKind::ContinuousContribution),
        ));
    }
    None
}

#[test]
fn retention_requires_an_unconditional_all_zone_source() {
    let rule = ir::Change::Rule(ir::RuleChange::Unique(
        ir::UniqueObjectRule::CountersFollowBetweenZones,
    ));
    let kind = ir::StaticKind::Ordinary;
    let source = ir::EffectSubjects::Objects(ir::ObjectSet::AnyZone(
        ir::ObjectFilter::SameObject(ir::ObjectRef::Source),
    ));
    let changes = [rule];
    let mut lowering = Lowering::default();
    let node = form(&mut lowering, &kind, &source, &changes, None)
        .unwrap()
        .unwrap();
    let super::super::NodeAbility::Static(node) = node else {
        panic!("expected a static ability");
    };
    assert_eq!(node.zones, Some(vec![crate::AbilityZone::Any]));
    vizier_rules::verify(&node.program, &vizier_rules::NativeRegistry::default()).unwrap();
    assert!(matches!(
        vizier_content_magic::decode_static_restriction(&node.program),
        Ok(vizier_content_magic::StaticRestriction::CountersFollowBetweenZones)
    ));
    assert_eq!(RestrictionKind::from_tag(255), None);
    let all = ir::EffectSubjects::Objects(ir::ObjectSet::AnyZone(ir::ObjectFilter::Any));
    assert!(form(&mut lowering, &kind, &all, &changes, None).is_none());
    lowering.zones = Some(vec![crate::AbilityZone::Graveyard]);
    assert!(form(&mut lowering, &kind, &source, &changes, None).is_none());
}
