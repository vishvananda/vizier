//! Owner of `ir::Change` and `ir::Duration` for `CreateContinuousEffect`:
//! a continuous effect a resolving spell creates (rule 611.2).
//!
//! The resolution program captures the affected object and each change's
//! values, then creates the effect for the ability. Each change is one
//! contribution program that loads its captured values. The affected set
//! and the values are determined once, as the spell resolves (rule
//! 611.2c, 608.2h).

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, CaptureKind, CaptureSpec, CapturedRuleKind, ContributionKind,
    DurationKind, IR_VERSION, IterationAuthority, Operation, Program, ProgramKind, Register,
    RestrictionKind, ValueType,
};

use super::bindings::{Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability, Refused};
use super::objects::{self, Objects};
use super::rule_change::Temporary;
use super::{players, values};

#[path = "become_copy.rs"]
mod become_copy;
#[path = "continuous_arrival.rs"]
mod entry;
pub(super) use entry::this_turn as entry_rule_this_turn;
pub(super) use entry::{arrival as arrival_changes, aura_arrival};
#[path = "continuous_characteristics.rs"]
mod characteristic;
#[path = "continuous_color_set.rs"]
mod color_set;
#[path = "continuous_combat_tax.rs"]
mod combat_tax;
#[path = "continuous_creation.rs"]
mod creation;
#[path = "continuous_each_member.rs"]
mod each_member;
#[path = "continuous_live_rule.rs"]
pub(super) mod live;
#[path = "continuous_multiple.rs"]
mod multiple;
#[path = "continuous_player_rule.rs"]
mod player_rule;
pub(in crate::oracle_node) use player_rule::attack_ban_of_players;
pub(in crate::oracle_node) use player_rule::lower as player_rules_for_a_time;
#[path = "continuous_prohibition.rs"]
pub(super) mod prohibition;
#[path = "continuous_rule_effect.rs"]
mod rule_effects;
#[cfg(test)]
use rule_effects::skip_next_untap;
use rule_effects::{
    force_blocks, grant_damage_history, granted_damage_history_rule, lone_rules, rule_effect,
};
#[path = "continuous_triggered_grant.rs"]
mod triggered_grant;
pub(super) use multiple::{combine, finish_keyword};
pub(super) use prohibition::{contribution as block_contribution, static_block};
pub(super) use triggered_grant::check_links as check_grant_links;
pub(super) use triggered_grant::permanent_set;

/// The quoted ability beneath its presentation and the zones it states.
fn unscoped(ability: &ir::Ability) -> &ir::Ability {
    if let ir::Ability::WithPresentation { ability, .. }
    | ir::Ability::Scoped {
        ability,
        condition: None,
        ..
    } = ability
    {
        return unscoped(ability);
    }
    ability
}

/// Whether a quoted ability is an ability of its own, which needs a companion
/// definition: not a keyword marker and not a rule about casting the card.
pub(super) fn has_companion(ability: &ir::Ability) -> bool {
    let quoted = unscoped(ability);
    triggered_grant::is_triggered(quoted)
        || !matches!(
            quoted,
            ir::Ability::Keyword(..) | ir::Ability::Mechanic { .. } | ir::Ability::Casting(..)
        )
}

/// Lower the companion definition of the quoted ability that `change` gives,
/// with the checks of a temporary grant. The result is its place among the
/// grants of the body.
pub(super) fn quoted_companion(
    lowering: &mut Lowering,
    scope: &mut Scope,
    change: &ir::Change,
) -> Lowered<i64> {
    let ir::Change::GrantAbility(ability) = change else {
        unreachable!("the caller selects a quoted ability");
    };
    if matches!(unscoped(ability), ir::Ability::Activated { .. }) {
        multiple::activated_grant(lowering, scope, change, ability)?;
    } else {
        let before = scope.continuous_grants.len();
        triggered_grant::recorded(lowering, scope, change, ability)?;
        // This reader names one companion.
        if scope.continuous_grants.len() != before + 1 {
            return Err(lowering.refuse(
                "Change",
                change,
                NodeCapability::Engine("granted ability of several events on this recipient"),
            ));
        }
    }
    Ok(i64::try_from(scope.continuous_grants.len()).expect("bounded grants") - 1)
}

/// Read a temporary no-assignment change and the object it affects.
pub(super) fn delayed_combat_fact(
    operation: &ir::Operation,
) -> Option<super::bindings::DelayedCombatFact> {
    if let ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::EventSubject)),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::LiveObjects,
    } = operation
        && matches!(
            changes.as_slice(),
            [ir::Change::Rule(ir::RuleChange::CombatDamage(
                ir::CombatDamageRule::NoAssignment
            ))]
        )
    {
        return Some(super::bindings::DelayedCombatFact::EventSubjectNoCombatAssignment);
    }
    if let ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected:
            ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Target { slot, index })),
        changes,
        duration: ir::Duration::EndOfTurn,
        evaluation: ir::EffectEvaluation::LiveObjects,
    } = operation
        && matches!(
            changes.as_slice(),
            [ir::Change::Rule(ir::RuleChange::CombatDamage(
                ir::CombatDamageRule::NoAssignment
            ))]
        )
    {
        return Some(super::bindings::DelayedCombatFact::NoCombatAssignment {
            slot: slot.0,
            index: *index,
        });
    }
    None
}

/// The affected object's capture. Each change's values follow it.
pub(super) const AFFECTED: CaptureSpec = CaptureSpec {
    tag: 0,
    kind: CaptureKind::LockedTarget,
    value_type: ValueType::Target,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Emission {
    Contribution(ContributionKind),
    Restriction(RestrictionKind),
    /// An act that the affected object can't take part in, as the static
    /// ability states it.
    Prohibition(vizier_rules::ProhibitedAct),
    GrantedStatic,
    GrantedInstance,
    /// Protection from the colors of the change's one value, a color set.
    /// The contribution reads the affected object too (rule 702.16).
    ColorProtection,
    /// The affected object loses all abilities (rules 613.1f and 613.7).
    AbilityLoss,
    /// The affected object takes the change's one value, which this
    /// resolution chose (rule 608.2d). The engine reads it from the capture.
    Captured(ContributionKind),
}

/// One change and the values it reads.
struct Change {
    kind: Emission,
    values: Vec<Register>,
    /// Values the contribution holds as constants, which the catalog's
    /// decoder of the contribution reads. The resolution program does not
    /// capture them.
    constants: Option<Vec<i64>>,
}

/// The fields of `Operation::CreateContinuousEffect`.
pub struct Effect<'a> {
    pub source: &'a ir::ObjectRef,
    pub affected: &'a ir::EffectSubjects,
    pub changes: &'a [ir::Change],
    pub duration: &'a ir::Duration,
    pub evaluation: &'a ir::EffectEvaluation,
}

impl<'a> Effect<'a> {
    /// The same effect for some of its changes.
    pub(super) fn with_changes(&self, changes: &'a [ir::Change]) -> Self {
        Self {
            source: self.source,
            affected: self.affected,
            changes,
            duration: self.duration,
            evaluation: self.evaluation,
        }
    }
}

/// Whether the affected objects are the permanents of one announced group.
/// Whether the subjects are identities that the effect fixes. A target group
/// names them only when it targets permanents.
fn fixed_subjects(scope: &Scope, effect: &Effect<'_>) -> bool {
    if let ir::EffectSubjects::Objects(ir::ObjectSet::Targets(slot)) = effect.affected
        && !matches!(effect.evaluation, ir::EffectEvaluation::Snapshot)
    {
        return scope
            .bindings
            .group(slot.0)
            .is_some_and(|group| group.permanent);
    }
    live::fixed_set(effect.affected, effect.evaluation)
}

/// The cards of graveyards that a casting grant affects, when the effect
/// gives casting keywords and no other change. A set of cards is fixed as the
/// effect begins (rule 611.2c), and a card that leaves its graveyard is a new
/// object that the effect does not affect (rule 400.7). `None` is another
/// effect.
fn graveyard_subjects(
    lowering: &mut Lowering,
    scope: &mut Scope,
    effect: &Effect<'_>,
) -> Option<Lowered<Objects>> {
    let casting = |change: &ir::Change| {
        matches!(change, ir::Change::GrantAbility(ability)
            if super::casting_grant::read(ability).is_some() || multiple::of_card(ability))
    };
    if effect.changes.is_empty() || !effect.changes.iter().all(casting) {
        return None;
    }
    let ir::EffectSubjects::Objects(set) = effect.affected else {
        return None;
    };
    if let ir::ObjectSet::InZone {
        objects: inner,
        zone: ir::EventZone::Graveyard,
    } = set
    {
        return Some(objects::lower_objects(lowering, scope, inner));
    }
    let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                zone: ir::EventZone::Graveyard,
                players,
            },
        kind: ir::ObjectKind::Card,
        filter,
    } = set
    else {
        return None;
    };
    Some(
        objects::graveyard_cards(lowering, scope, players, filter)
            .map(|cards| Objects::Set(cards, vizier_rules::MAXIMUM_BOUNDED_ITEMS)),
    )
}

fn lower_subjects(
    lowering: &mut Lowering,
    scope: &mut Scope,
    affected: &ir::EffectSubjects,
    capture_source: bool,
) -> Lowered<Objects> {
    match affected {
        ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
            if capture_source =>
        {
            scope.source_object().map(Objects::One).ok_or_else(|| {
                lowering.refuse(
                    "ObjectRef",
                    &ir::ObjectRef::Source,
                    NodeCapability::Engine("the source as an object in this frame"),
                )
            })
        }
        ir::EffectSubjects::Objects(set) => lowering.field("Objects", |lowering| {
            objects::lower_objects(lowering, scope, set)
        }),
        ir::EffectSubjects::Players(..) => Err(lowering.refuse(
            "EffectSubjects",
            affected,
            NodeCapability::Slot("affected players"),
        )),
    }
}
fn capture_group(
    changes: &[Change],
    capture_source: bool,
    affected: CaptureSpec,
) -> multiple::Group {
    let mut group = multiple::build_from(changes, affected);
    if capture_source {
        let source_capture = CaptureSpec {
            tag: affected.tag,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        };
        group.captures[0] = source_capture;
        for program in &mut group.programs {
            program.captures[0] = source_capture;
        }
    }
    group
}

/// Create the effect on one object, or on each object of a set the spell
/// selects as it resolves. The engine finds an ability's contributions by
/// the ability. Repeated applications may share a program only when all
/// parameters are rebound at each application.
pub fn create(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
) -> Lowered<()> {
    if scope.pair_keyword_payload {
        if !matches!(effect.source, ir::ObjectRef::Source)
            || !multiple::is_pair_other(effect.affected)
            || !matches!(effect.duration, ir::Duration::EndOfTurn)
            || !matches!(effect.evaluation, ir::EffectEvaluation::Snapshot)
            || scope.pair_keyword.is_some()
        {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Slot("pair keyword payload"),
            ));
        }
        let [ir::Change::GrantKeyword(keyword)] = effect.changes else {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Slot("pair keyword change"),
            ));
        };
        scope.pair_keyword = Some(super::keyword::marker(lowering, keyword)?);
        return Ok(());
    }
    super::listed_choice::take_held(scope, effect);
    if super::protection_choice::reads(effect)
        && let Some(choice) = scope.protection_choice.take()
    {
        return super::protection_choice::create(lowering, scope, operation, effect, choice);
    }
    if scope.chosen_keyword.is_none()
        && effect.changes.iter().any(|change| {
            matches!(change, ir::Change::ChosenAbility)
                || matches!(change, ir::Change::LosesAbility(operand) if chosen_ability(operand))
        })
        && let Some(listed) = scope.listed_keywords.clone()
    {
        return super::listed_choice::keyword_effect(lowering, scope, operation, effect, &listed);
    }
    if let [ir::Change::GrantAbilityIfAbsent(ability)] = effect.changes {
        return conditional_ability_grant(lowering, scope, operation, effect, ability);
    }
    if let Some((receipt, 1)) = scope.target_mana_payment {
        if super::delayed_activation::attack_rule(operation) && scope.before_delay {
            scope.target_mana_payment = Some((receipt, 2));
            return Ok(());
        }
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("target attack requirement"),
        ));
    }
    if become_copy::is_copy(effect.changes) {
        return become_copy::create(lowering, scope, operation, effect);
    }
    if scope.resolution == Resolution::Activated
        && scope.extent == super::bindings::Extent::Step
        && scope.whole_step
        && !scope.final_step
        && scope.arrival_grant.is_none()
        && scope.scheduled.is_none()
        && matches!(effect.source, ir::ObjectRef::Source)
        && matches!(effect.duration, ir::Duration::Indefinite)
        && matches!(effect.evaluation, ir::EffectEvaluation::Snapshot)
        && let ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Result {
            result,
            index: 0,
            phase: ir::ObjectPhase::After,
        })) = effect.affected
        && scope.bindings.single_target().is_some_and(|target| {
            scope.battlefield_transition_producers.get(&result.0) == Some(&target.register)
        })
        && let [ir::Change::GrantAbility(ability)] = effect.changes
        && matches!(
            ability.as_ref(),
            ir::Ability::Mechanic {
                mechanic: ir::Mechanic::CumulativeUpkeep,
                ..
            }
        )
    {
        let super::frame::NodeAbility::Group(mut group) =
            super::frame::lower_ability(lowering, ability)?
        else {
            return Err(lowering.refuse(
                "Change",
                &effect.changes[0],
                NodeCapability::Slot("arrival grant"),
            ));
        };
        if group.parts.len() != 1 {
            return Err(lowering.refuse(
                "Change",
                &effect.changes[0],
                NodeCapability::Slot("one arrival grant"),
            ));
        }
        let mut part = group.parts.remove(0);
        part.role = super::group::PartRole::ArrivalGrantCompanion;
        scope.arrival_grant = Some((result.0, Box::new(part)));
        return Ok(());
    }
    // This rule affects creatures controlled by the active player throughout
    // the turn. The runtime rule binds that player, not a snapshot of creatures.
    if scope.resolution == Resolution::Spell
        && scope.extent == super::bindings::Extent::Step
        && scope.before_delay
        && !scope.bindings.announces()
        && scope.emitter.body_is_empty()
        && matches!(effect.source, ir::ObjectRef::Source)
        && matches!(effect.duration, ir::Duration::EndOfTurn)
        && matches!(effect.evaluation, ir::EffectEvaluation::LiveObjects)
        && matches!(effect.affected, ir::EffectSubjects::Objects(subjects) if objects::active_player_creatures(subjects))
        && matches!(
            effect.changes,
            [ir::Change::Rule(ir::RuleChange::RequireCombat {
                action: ir::ObjectAction::Attack(ir::AttackDefenders::Any),
                amount: ir::RequirementAmount::Each,
            })]
        )
    {
        scope.ability();
        let player = players::lower_player(lowering, scope, &ir::PlayerRef::Active)?;
        let target = objects::as_target(scope, player);
        scope.emitter.capture(CaptureSpec {
            tag: crate::compiler_schedule::SCHEDULED_OBJECT_CAPTURE,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        });
        scope.emitter.push(Operation::Capture {
            capture_tag: crate::compiler_schedule::SCHEDULED_OBJECT_CAPTURE,
            value: target,
        });
        apply_rule(
            scope,
            CapturedRuleKind::AttackIfAble,
            target,
            DurationKind::UntilEndOfTurn,
        );
        scope.registered_attack_player = Some(target);
        return Ok(());
    }
    if scope.block_pump.is_some() {
        if scope.block_pump == Some(false)
            && matches!(effect.source, ir::ObjectRef::Source)
            && matches!(
                effect.affected,
                ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::EventSubject))
            )
            && matches!(effect.duration, ir::Duration::EndOfTurn)
            && matches!(effect.evaluation, ir::EffectEvaluation::Snapshot)
            && matches!(
                effect.changes,
                [ir::Change::Pump {
                    power: ir::Expr::Constant(0),
                    toughness: ir::Expr::Constant(1)
                }]
            )
        {
            scope.block_pump = Some(true);
            return Ok(());
        }
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("block event pump"),
        ));
    }
    if scope.bindings.combat_targets == Some(super::targets::CombatTargets::Defender) {
        return force_blocks(lowering, scope, operation, effect);
    }
    ordinary_effect(lowering, scope, operation, effect)
}

#[path = "conditional_grant.rs"]
mod conditional_grant;
use conditional_grant::conditional_ability_grant;

/// "You choose which creatures block and how", or how the creatures of
/// your opponents block. The first covers every creature, the second only
/// those of your opponents (rule 509.1).
fn chooses_blocks(decision: &ir::GameDecision) -> Option<CapturedRuleKind> {
    match decision {
        ir::GameDecision::WhichCreaturesBlock => Some(CapturedRuleKind::ControlBlockers),
        ir::GameDecision::HowCreaturesBlock(blockers) => matches!(
            blockers,
            ir::ObjectFilter::AllOf(members) if matches!(
                members.as_slice(),
                [
                    ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature),
                    ir::ObjectFilter::ControlledBy(ir::PlayerSet::OpponentsOf(
                        ir::PlayerRef::AbilityController
                    )),
                ]
            )
        )
        .then_some(CapturedRuleKind::ControlOpposingBlockers),
        ir::GameDecision::WhichCreaturesAttack
        | ir::GameDecision::HowPlayersVote
        | ir::GameDecision::CombatDamageOf(_)
        | ir::GameDecision::SearchesOf(_) => None,
    }
}

/// The controller is the player making the declaration, including when
/// another player controls the creatures that can block.
fn control_of_blocks(
    lowering: &mut Lowering,
    scope: &mut Scope,
    effect: &Effect<'_>,
    rule: CapturedRuleKind,
) -> Lowered<()> {
    if !matches!(effect.source, ir::ObjectRef::Source)
        || !matches!(
            effect.affected,
            ir::EffectSubjects::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
        || !matches!(effect.evaluation, ir::EffectEvaluation::LiveObjects)
        || !matches!(
            effect.duration,
            ir::Duration::EndOfCombat | ir::Duration::EndOfTurn
        )
    {
        return Err(lowering.refuse(
            "Change",
            &effect.changes[0],
            NodeCapability::Engine("control of blocks only by you until end of combat"),
        ));
    }
    let controller = scope.controller();
    let subject = objects::as_target(scope, controller);
    apply_rule(
        scope,
        rule,
        subject,
        if matches!(effect.duration, ir::Duration::EndOfTurn) {
            DurationKind::UntilEndOfTurn
        } else {
            DurationKind::UntilEndOfCombat
        },
    );
    Ok(())
}

fn ordinary_effect(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
) -> Lowered<()> {
    if let [ir::Change::PlayerRule(ir::PlayerRule::Decides(decision))] = effect.changes
        && let Some(rule) = chooses_blocks(decision)
    {
        return control_of_blocks(lowering, scope, effect, rule);
    }
    if matches!(effect.source, ir::ObjectRef::Source)
        && matches!(
            effect.affected,
            ir::EffectSubjects::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
        )
        && matches!(effect.evaluation, ir::EffectEvaluation::LiveObjects)
        && matches!(
            effect.duration,
            ir::Duration::UntilNextTurn(ir::PlayerRef::AbilityController)
        )
        && effect.changes.iter().any(|change| {
            matches!(
                change,
                ir::Change::PlayerRule(
                    ir::PlayerRule::LifeTotalLocked
                        | ir::PlayerRule::GrantKeyword(ir::PlayerKeyword::Protection(_))
                )
            )
        })
    {
        let mut rules = Vec::new();
        for change in effect.changes {
            let rule = if let ir::Change::PlayerRule(ir::PlayerRule::LifeTotalLocked) = change {
                CapturedRuleKind::PlayerLifeTotalLocked
            } else if let ir::Change::PlayerRule(ir::PlayerRule::GrantKeyword(
                ir::PlayerKeyword::Protection(protection),
            )) = change
                && matches!(
                    protection.as_ref(),
                    ir::Protection::Objects {
                        kind: ir::ObjectKind::Any,
                        filter: ir::ObjectFilter::Any
                    }
                )
            {
                CapturedRuleKind::PlayerProtectionFromEverything
            } else {
                return Err(lowering.refuse(
                    "Change",
                    change,
                    NodeCapability::Engine("a timed player rule that no reader states"),
                ));
            };
            rules.push(rule);
        }
        let controller = scope.controller();
        let subject = objects::as_target(scope, controller);
        let duration = DurationKind::UntilNextTurn {
            player: vizier_rules::DurationPlayer::EffectController,
        };
        for rule in rules {
            apply_rule(scope, rule, subject, duration.clone());
        }
        return Ok(());
    }
    // Granting a static keyword loss to the source makes its attachment
    // lose that keyword for as long as the source remains on the battlefield.
    if let [ir::Change::GrantAbility(ability)] = effect.changes
        && let Some(operand) = super::static_ability::attached_keyword_loss(ability)
        && matches!(effect.source, ir::ObjectRef::Source)
        && matches!(
            effect.affected,
            ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        )
        && matches!(effect.duration, ir::Duration::Indefinite)
        && matches!(effect.evaluation, ir::EffectEvaluation::Snapshot)
        && scope.resolution == Resolution::Triggered
        && scope.source_entry
        && scope.continuous.is_empty()
        && scope.emitter.capture_available(0)
    {
        let keyword = super::keyword::removed(lowering, operand)?;
        let ability = scope.ability();
        let capture = CaptureSpec {
            tag: 0,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        };
        let value = scope.emitter.constant(keyword.runtime_tag());
        scope.emitter.capture(capture);
        scope.emitter.push(Operation::Capture {
            capture_tag: capture.tag,
            value,
        });
        let captured = Register::new(0, ValueType::Int);
        scope.continuous.push(Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::ContinuousContribution,
            parameters: Vec::new(),
            captures: vec![capture],
            required_capabilities: std::collections::BTreeSet::new(),
            operations: vec![
                Operation::LoadCapture {
                    out: captured,
                    capture_tag: capture.tag,
                },
                Operation::EmitContribution {
                    kind: ContributionKind::RemoveKeyword,
                    inputs: vec![captured],
                },
                Operation::Return,
            ],
        });
        if !scope.keywords.contains(&keyword) {
            scope.keywords.push(keyword);
        }
        create_effect(scope, ability, DurationKind::WhileSource, None);
        return Ok(());
    }
    if let Some(fact) = scope.alternate_top.take() {
        let valid = matches!(effect.changes, [ir::Change::PlayerRule(ir::PlayerRule::PlayPermission {
            action: ir::CardPlayAction::Either,
            cards: ir::ObjectSet::Transition { result, phase: ir::ObjectPhase::After },
            origins, filter: ir::ObjectFilter::Any, terms: None, cast_effects: None, counter_payment: None,
        })] if Some(result.0) == fact.joined && matches!(origins.0.as_slice(), [ir::EventZone::Exile]))
            && matches!(effect.source, ir::ObjectRef::Source)
            && matches!(
                effect.affected,
                ir::EffectSubjects::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
            )
            && matches!(
                effect.duration,
                ir::Duration::UntilEndOfNextTurn(ir::PlayerRef::AbilityController)
            )
            && matches!(effect.evaluation, ir::EffectEvaluation::LiveObjects)
            && scope.final_step;
        if !valid {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Binding("alternate top play permission"),
            ));
        }
        scope.controller();
        scope.emitter.parameter(ValueType::Bool);
        scope.emitter.parameter(ValueType::Int);
        let program = vizier_rules::freerunning_top_exile_program(fact.count).ok_or_else(|| {
            lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Slot("bounded top exile"),
            )
        })?;
        if !scope.emitter.emit_sole_program(program) {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Binding("alternate top program"),
            ));
        }
        return Ok(());
    }
    let source_shroud = source_shroud_operand(scope, effect);
    if scope.choice.is_none()
        && scope.chosen_color.is_none()
        && let [ir::Change::GrantKeyword(ir::Keyword::Protection(quality))] = effect.changes
        && super::keyword::source_chosen_color(quality)
    {
        return grant_source_color_protection(lowering, scope, operation, effect);
    }
    if consume_damage_receipt(scope, effect) {
        return Ok(());
    }
    if scope.random_opponent {
        return require_random_attack(lowering, scope, operation, effect);
    }
    if let Some(result) = player_action_effect(lowering, scope, operation, effect) {
        return result;
    }
    if let Some(result) = super::library_access::top_exile_permission(lowering, scope, effect) {
        return result;
    }
    if let Some(result) = super::play_grant::lower(lowering, scope, effect) {
        return result;
    }
    if let Some((grants, rest)) = super::play_grant::split(effect) {
        ordinary_effect(lowering, scope, operation, &effect.with_changes(&grants))?;
        return ordinary_effect(lowering, scope, operation, &effect.with_changes(&rest));
    }
    if let Some(result) = super::library_access::temporary_player_rule(lowering, scope, effect) {
        return result;
    }
    if let Some(result) = super::spell_rule_effect::lower(lowering, scope, effect) {
        return result;
    }
    if let Some(result) = player_rule::lower(lowering, scope, operation, effect) {
        return result;
    }
    if let [ir::Change::SetController(player @ ir::PlayerRef::Extreme { .. })] = effect.changes {
        return create_unique_controller(lowering, scope, operation, effect, player);
    }
    if scope.choice.is_some() && !super::chosen::open_for_creation(scope, effect) {
        return super::chosen::consume(lowering, scope, operation, effect);
    }
    if super::voting::protect(scope, operation) {
        return Ok(());
    }
    ordinary_object_effect(lowering, scope, operation, effect, source_shroud)
}

fn object_group(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    changes: &[Change],
    capture_source: bool,
    repeated: bool,
) -> Lowered<multiple::Group> {
    // The source-combat shield reserves capture zero. Keep the following
    // snapshot on its own creation group, only for the proved same-target
    // mana-value toughness adjustment.
    let shield_pump = scope.source_combat_marker
        && !repeated
        && scope.final_step
        && scope.resolution == Resolution::Spell
        && matches!(effect.source, ir::ObjectRef::Source)
        && matches!(effect.duration, ir::Duration::EndOfTurn)
        && matches!(effect.evaluation, ir::EffectEvaluation::Snapshot)
        && matches!((effect.affected, effect.changes),
        (ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Target { slot, index })),
         [ir::Change::Pump { power: ir::Expr::Constant(0), toughness: ir::Expr::ObjectProperty {
             object: ir::ObjectRef::Target { slot: value_slot, index: value_index },
             property: ir::Property::ManaValue, information: ir::Information::CurrentOrLastKnown,
         }}]) if slot.0 == value_slot.0 && index == value_index
             && scope.bindings.target(slot.0, *index).is_some_and(|binding| {
                 binding.permanent && scope.emitter.effects().any(|operation| matches!(operation,
                     Operation::ApplyAction { kind: ActionKind::CreateObjectCombatDamagePrevention, inputs, .. }
                     if inputs.as_slice() == [binding.register]))
             }));
    let first_capture = if shield_pump {
        creation::next(lowering, scope, operation, changes)?
    } else {
        AFFECTED
    };
    let first = capture_group(changes, capture_source, first_capture);
    if shield_pump {
        creation::check_contributions(lowering, operation, &first.programs, first_capture)?;
    }
    let group = if !repeated {
        scope.continuous.clone_from(&first.programs);
        scope.continuous_repeatable = multiple::repeatable(effect);
        first
    } else if scope.continuous_repeatable
        && multiple::repeatable(effect)
        && first.programs == scope.continuous
    {
        first
    } else {
        let own = creation::next(lowering, scope, operation, changes)?;
        let group = capture_group(changes, capture_source, own);
        creation::check_contributions(lowering, operation, &group.programs, own)?;
        scope.continuous.extend_from_slice(&group.programs);
        scope.continuous_repeatable = false;
        group
    };
    Ok(group)
}

/// A rule over objects needs subjects and a duration that it can keep.
fn check_rule_subjects(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    (changes, duration): (&[Change], &DurationKind),
    describes_set: bool,
) -> Lowered<()> {
    let walls = Emission::Restriction(RestrictionKind::CantBeBlockedByWalls);
    if changes.iter().any(|c| c.kind == walls)
        && (changes.len() != 1
            || !matches!(effect.duration, ir::Duration::EndOfTurn)
            || !stable_attack_rule_subject(effect.affected, effect.evaluation))
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("wall restriction duration or subject"),
        ));
    }
    // A timed rule is kept on captured objects. It also applies to later
    // members of a described set (rule 611.2c), which it cannot keep.
    let timed = |c: &Change| {
        matches!(c.kind, Emission::Restriction(_) | Emission::Prohibition(_)) && c.kind != walls
    };
    if changes.iter().any(timed) {
        if !fixed_subjects(scope, effect) {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("timed rule over a live set of objects"),
            ));
        }
        // A restriction effect keeps no duration condition but the control
        // of its source, which is part of the duration.
        if let DurationKind::WhileConditions(conditions) = duration
            && !is_source_control(conditions)
        {
            return Err(lowering.refuse(
                "Duration",
                effect.duration,
                NodeCapability::Engine("timed rule while a condition holds"),
            ));
        }
    }
    // A described set must not be frozen. A set of identities is fixed as
    // the effect begins (rule 611.2c).
    if describes_set && !fixed_subjects(scope, effect) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("rule over a set that no predicate describes"),
        ));
    }
    Ok(())
}

fn ordinary_object_effect(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    source_shroud: bool,
) -> Lowered<()> {
    if damage_history::prevent_regeneration(lowering, scope, effect)? {
        return Ok(());
    }
    upgrade::check(lowering, scope, operation, effect)?;
    if countered_land(scope, effect) {
        return Ok(());
    }
    if let [ir::Change::GrantAbility(ability)] = effect.changes
        && let Some(rule) = granted_damage_history_rule(ability)
    {
        return grant_damage_history(lowering, scope, operation, effect, rule);
    }
    check_keyword_loss(lowering, scope, operation, effect)?;
    if let Some(blockers) = prohibition::described_blockers(effect.changes) {
        return prohibition::create_block(lowering, scope, operation, effect, blockers);
    }
    // A rule that no contribution holds is a rule effect of its own beside
    // the other changes of the sentence (rule 611.2).
    let described = live::described(effect.affected, effect.evaluation).is_some();
    let (alone, rest) = lone_rules(lowering, effect.changes, described);
    if !alone.is_empty() {
        if !rest.is_empty() {
            let rest = Effect {
                changes: &rest,
                ..*effect
            };
            ordinary_object_effect(lowering, scope, operation, &rest, source_shroud)?;
        }
        for rule in alone {
            rule_effect(lowering, scope, operation, effect, rule)?;
        }
        return Ok(());
    }
    if each_member::applies(effect) {
        return each_member::create(lowering, scope, operation, effect);
    }
    // A conditional keyword joins the creation of the pump that precedes it.
    let repeated = !scope.continuous.is_empty();
    let conditional_grant = repeated
        && scope.emitter.in_cast_timing_branch()
        && scope.continuous_repeatable
        && scope.resolution == Resolution::Spell
        && matches!(effect.changes, [ir::Change::GrantKeyword(_)])
        && matches!(effect.duration, ir::Duration::EndOfTurn)
        && matches!(effect.evaluation, ir::EffectEvaluation::Snapshot);
    // This contribution captures the source object as the effect is created.
    if matches!(effect.changes, [ir::Change::Rule(rule)] if matches!(rule,
        ir::RuleChange::Prohibit(ir::ObjectAction::BeBlocked(ir::ObjectFilter::Any))))
        && matches!(
            effect.affected,
            ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        )
        && matches!(effect.source, ir::ObjectRef::Source)
    {
        return create_unblockable_source(lowering, scope, operation, effect);
    }
    if effect
        .changes
        .iter()
        .any(|change| matches!(change, ir::Change::GainAbilitiesOf { .. }))
        && (!matches!(effect.evaluation, ir::EffectEvaluation::Snapshot)
            || !matches!(effect.duration, ir::Duration::EndOfTurn)
            || effect.changes.len() != 1
            || !(triggered_grant::permanents(lowering, scope, effect.affected)
                || matches!(
                    effect.affected,
                    ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
                )))
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("ability grant outside a single end-of-turn snapshot"),
        ));
    }
    let source = check_effect_source(lowering, effect);
    // The ability parameter precedes the values, as in every effect the
    // engine creates for an ability.
    let ability = scope.ability();
    let duration = lowering.field("duration", |lowering| {
        contribution_duration(lowering, effect, scope.resolution)
    });
    let subject = if let ir::EffectSubjects::Objects(ir::ObjectSet::One(object)) = effect.affected
        && matches!(effect.evaluation, ir::EffectEvaluation::Snapshot)
    {
        Some(object)
    } else {
        None
    };
    multiple::check_grant_recipients(lowering, scope, operation, effect, subject)?;
    let controller_untap = matches!(effect.duration, ir::Duration::UntilNextUntapStep(_));
    scope.static_instance = check_static_grant(lowering, scope, operation, effect, subject)?;
    let changes = lower_changes(lowering, scope, effect.changes, subject, controller_untap);
    if changes.as_ref().is_ok_and(|changes| {
        changes.iter().any(|change| {
            change.kind == Emission::Contribution(ContributionKind::CanAttackAsThoughNoDefender)
        })
    }) && !stable_attack_rule_subject(effect.affected, effect.evaluation)
        && !live::fixed_set(effect.affected, effect.evaluation)
    {
        return Err(lowering.field("affected", |lowering| {
            lowering.refuse(
                "EffectSubjects",
                effect.affected,
                NodeCapability::Engine("attack exception for a set that no predicate describes"),
            )
        }));
    }
    // The source is an object parameter even when the announcement already
    // occupies the target slot. A control change or an ability grant retains
    // that exact incarnation in the SourceAtCreation capture.
    let capture_source = matches!(subject, Some(ir::ObjectRef::Source))
        && scope.bindings.announces()
        && changes.as_deref().is_ok_and(|changes| {
            sets_captured_controller(changes)
                || changes.iter().any(|change| {
                    change.kind
                        == Emission::Contribution(
                            ContributionKind::GrantActivatedAbilitiesFromPermanent,
                        )
                })
        });
    let affected = lowering.field("affected", |lowering| {
        graveyard_subjects(lowering, scope, effect)
            .unwrap_or_else(|| lower_subjects(lowering, scope, effect.affected, capture_source))
    });
    let (duration, changes, affected) = (duration?, changes?, affected?);
    source?;
    if conditional_grant {
        if let Objects::One(target) = affected
            && multiple::optional_keyword(scope, target, &changes)
        {
            return Ok(());
        }
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("conditional keyword subject"),
        ));
    }
    let describes_set = matches!(affected, Objects::Set(..));
    check_rule_subjects(
        lowering,
        scope,
        operation,
        effect,
        (&changes, &duration),
        describes_set,
    )?;
    let present = source_presence(lowering, scope, effect.duration, &duration)?;
    if matches!(scope.resolution, Resolution::Activated)
        && let Some(source) = scope.bindings.bound_source_object()
    {
        scope.emitter.capture_source(source);
    }
    // Keep this instruction's contribution programs and captures together.
    // A repeat of one pump rebinds the captures of the only creation. Each
    // other later effect has captures of its own.
    let group = object_group(
        lowering,
        scope,
        operation,
        effect,
        &changes,
        capture_source,
        repeated,
    )?;
    let affected_tag = group.captures[0].tag;
    for spec in group.captures {
        scope.emitter.capture(spec);
    }
    let values = group.values;
    let emit = |scope: &mut Scope, target: Register| {
        scope.emitter.push(Operation::Capture {
            capture_tag: affected_tag,
            value: target,
        });
        for (capture_tag, value) in &values {
            scope.emitter.push(Operation::Capture {
                capture_tag: *capture_tag,
                value: *value,
            });
        }
        create_effect(scope, ability, duration.clone(), present);
    };
    match affected {
        Objects::One(object) => {
            let target = if capture_source {
                object
            } else {
                objects::as_target(scope, object)
            };
            emit(scope, target);
            if !capture_source
                && affected_tag == AFFECTED.tag
                && matches!(subject, Some(ir::ObjectRef::Source))
            {
                scope.continuous_source = Some(target);
            }
        }
        // Each member receives its own effect, created as the spell
        // resolves.
        Objects::Set(set, maximum) => {
            // Rule 611.2c. Bind the set before iterating it, so later
            // references do not re-evaluate the filter after the changes.
            if let Some(result) = scope.result.filter(|id| *id != u32::MAX)
                && scope.affected_sets.insert(result, (set, maximum)).is_some()
            {
                return Err(lowering.refuse(
                    "Operation",
                    operation,
                    NodeCapability::Binding("duplicate affected set"),
                ));
            }
            let item = scope.emitter.register(ValueType::Object);
            scope.emitter.open_block();
            let target = objects::as_target(scope, item);
            emit(scope, target);
            let operations = scope.emitter.close_block();
            scope.emitter.push(Operation::ForEach {
                collection: set,
                item,
                maximum,
                authority: IterationAuthority::FiniteCollection,
                operations,
            });
        }
    }
    if source_shroud {
        scope.source_untap = Some(super::bindings::SourceUntapFact::Shroud);
    }
    Ok(())
}

/// A static ability that only states a rule about its holder is granted to
/// permanents that the effect fixes. The engine grants each other static
/// ability to one object only: the source of an activated ability, for an
/// indefinite time.
fn check_static_grant(
    lowering: &mut Lowering,
    scope: &Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    subject: Option<&ir::ObjectRef>,
) -> Lowered<bool> {
    let mut instance = false;
    let upgrade = matches!(subject, Some(ir::ObjectRef::Source))
        && matches!(effect.duration, ir::Duration::Indefinite);
    for change in effect.changes {
        let ir::Change::GrantAbility(ability) = change else {
            continue;
        };
        if !matches!(
            ability.as_ref(),
            ir::Ability::Static { .. } | ir::Ability::Conditional { .. }
        ) {
            continue;
        }
        let snapshot = matches!(effect.evaluation, ir::EffectEvaluation::Snapshot);
        if snapshot && upgrade && scope.resolution == Resolution::Activated {
            continue;
        }
        let rule = triggered_grant::is_rule(lowering, ability);
        let modifier = !rule && triggered_grant::is_modifier(lowering, ability);
        instance |= modifier;
        // A triggered ability upgrades its source only with an ability that
        // no instance grant reads: the Saga that "gains" a static ability.
        if !rule && !modifier && snapshot && upgrade && scope.resolution == Resolution::Triggered {
            continue;
        }
        let gap = if !rule && !modifier {
            "grant of a static ability that is more than a rule about its holder"
        } else if snapshot && triggered_grant::permanents(lowering, scope, effect.affected) {
            continue;
        } else {
            "static ability grant to a recipient that is not a fixed permanent"
        };
        return Err(lowering.refuse("Operation", operation, NodeCapability::Engine(gap)));
    }
    Ok(instance)
}

/// Whether the one change gives the object to a player that the effect
/// captured.
fn sets_captured_controller(changes: &[Change]) -> bool {
    matches!(
        changes,
        [Change {
            kind: Emission::Contribution(ContributionKind::SetControllerToCapturedPlayer),
            ..
        }]
    )
}

/// Consume independent target, rule and duration facts for the deployed
/// directed-attack action. Its two slots are creature then opponent.
fn grant_source_color_protection(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
) -> Lowered<()> {
    if lowering.single_entry_value() != Some(crate::EntryValueKind::Color)
        || lowering.origin != super::context::AbilityOrigin::Printed
        || scope.resolution != Resolution::Activated
        || !scope.final_step
        || !scope.emitter.body_is_empty()
        || !scope.bindings.single_permanent_target()
        || !matches!(effect.source, ir::ObjectRef::Source)
        || !matches!(effect.affected, ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Target { slot, index: 0 })) if slot.0 == 0)
        || !matches!(effect.duration, ir::Duration::EndOfTurn)
        || !matches!(effect.evaluation, ir::EffectEvaluation::Snapshot)
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("protection from the source's chosen color in this position"),
        ));
    }
    scope.source_chosen_color_protection = true;
    Ok(())
}

fn check_effect_source(lowering: &mut Lowering, effect: &Effect<'_>) -> Lowered<()> {
    if matches!(effect.source, ir::ObjectRef::Source) {
        Ok(())
    } else {
        Err(lowering.field("source", |lowering| {
            lowering.refuse(
                "ObjectRef",
                effect.source,
                NodeCapability::Slot("effect source"),
            )
        }))
    }
}

/// The runtime restriction applies to every player and every spell. Preserve
/// the live subject and duration rather than snapshotting the current players.
fn consume_damage_receipt(scope: &mut Scope, effect: &Effect<'_>) -> bool {
    if let ir::EffectSubjects::Objects(objects) = effect.affected
        && let Some(result) = objects::damaged_creatures(objects)
        && matches!(
            effect.changes,
            [ir::Change::Rule(ir::RuleChange::Prohibit(
                ir::ObjectAction::Regenerate
            ))]
        )
        && matches!(effect.source, ir::ObjectRef::Source)
        && matches!(effect.duration, ir::Duration::EndOfTurn)
        && matches!(effect.evaluation, ir::EffectEvaluation::LiveObjects)
        && scope.resolution == Resolution::Spell
        && scope.final_step
        && let Some((produced, amount)) = scope.damage_receipt
        && produced == result
        && scope.emitter.finish_damage_regeneration(amount)
    {
        scope.damage_receipt = None;
        return true;
    }
    false
}

fn player_action_effect(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
) -> Option<Lowered<()>> {
    if let [ir::Change::PlayerRule(rule @ ir::PlayerRule::SpecialAction { .. })] = effect.changes {
        return Some(super::player_rule::prevention_payment(
            lowering, scope, operation, effect, rule,
        ));
    }
    if matches!(effect.duration, ir::Duration::UntilPaid { .. }) {
        return Some(super::reversible_aura::begin(
            lowering, scope, operation, effect,
        ));
    }
    if let [ir::Change::PlayerRule(ir::PlayerRule::LifeForManaAction { life, mana })] =
        effect.changes
    {
        return Some(life_for_mana(
            lowering, scope, operation, effect, life, mana,
        ));
    }
    None
}

/// The permission action stores its recipient, cost, mana and expiry separately.
fn life_for_mana(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    life: &ir::Expr,
    mana: &ir::Operand,
) -> Lowered<()> {
    let ir::EffectSubjects::Players(players) = effect.affected else {
        return Err(lowering.refuse(
            "EffectSubjects",
            effect.affected,
            NodeCapability::Slot("life for mana recipient"),
        ));
    };
    let ir::Expr::Constant(cost) = life else {
        return Err(lowering.refuse("Expr", life, NodeCapability::Slot("life for mana cost")));
    };
    if u32::try_from(*cost).ok().is_none_or(|cost| cost == 0)
        || !matches!(mana, ir::Operand::Vocabulary { family, form } if family == "ManaProduceSymbol" && form == "ManaProduceC")
        || !matches!(effect.source, ir::ObjectRef::Source)
        || !matches!(effect.duration, ir::Duration::EndOfTurn)
        || !matches!(effect.evaluation, ir::EffectEvaluation::LiveObjects)
        || !matches!(scope.resolution, Resolution::Spell)
        || !matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("life for mana permission"),
        ));
    }
    let player = players::lower_single_player(lowering, scope, players)?;
    let cost = scope.emitter.constant(*cost);
    let kind = scope
        .emitter
        .constant(crate::mana_kind_program_tag(crate::ManaKind::Colorless));
    let amount = scope.emitter.constant(1);
    let duration = scope.emitter.register(ValueType::Duration);
    scope.emitter.push(Operation::ConstDuration {
        out: duration,
        value: DurationKind::UntilEndOfTurn,
    });
    super::operation::apply(
        scope,
        ActionKind::CreateLifePaidManaPermission,
        vec![player, cost, kind, amount, duration],
        1,
    );
    Ok(())
}

/// A source-control contribution captures the unique winner at resolution.
/// The current controller decoder accepts a source-at-creation capture here.
fn create_unique_controller(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    player: &ir::PlayerRef,
) -> Lowered<()> {
    if scope.resolution != Resolution::Triggered
        || scope.choice.is_some()
        || !scope.continuous.is_empty()
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("unique controller effect"),
        ));
    }
    if !matches!(effect.source, ir::ObjectRef::Source) {
        return Err(lowering.field("source", |lowering| {
            lowering.refuse(
                "ObjectRef",
                effect.source,
                NodeCapability::Slot("effect source"),
            )
        }));
    }
    if !matches!(
        effect.affected,
        ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
    ) || !matches!(effect.evaluation, ir::EffectEvaluation::Snapshot)
    {
        return Err(lowering.field("affected", |lowering| {
            lowering.refuse(
                "EffectSubjects",
                effect.affected,
                NodeCapability::Slot("source controller effect"),
            )
        }));
    }
    let duration = lowering.field("duration", |lowering| {
        contribution_duration(lowering, effect, scope.resolution)
    })?;
    if duration != DurationKind::Permanent {
        return Err(lowering.field("duration", |lowering| {
            lowering.refuse(
                "Duration",
                effect.duration,
                NodeCapability::Slot("permanent controller effect"),
            )
        }));
    }
    let source = scope.source_object().ok_or_else(|| {
        lowering.refuse(
            "ObjectRef",
            effect.source,
            NodeCapability::Engine("the source as an object in this frame"),
        )
    })?;
    let ability = scope.ability();
    let leaders = lowering.field("changes", |lowering| {
        super::players::unique_greatest_life(lowering, scope, player)
    })?;
    let leader = scope.emitter.register(ValueType::Player);
    scope.emitter.open_block();
    let controller = objects::as_target(scope, leader);
    let change = Change {
        kind: Emission::Contribution(ContributionKind::SetControllerToCapturedPlayer),
        values: vec![controller],
        constants: None,
    };
    let mut group = multiple::build(&[change]);
    let source_capture = CaptureSpec {
        tag: 0,
        kind: CaptureKind::SourceAtCreation,
        value_type: ValueType::Object,
    };
    group.captures[0] = source_capture;
    group.programs[0].captures[0] = source_capture;
    scope.continuous = group.programs;
    for capture in group.captures {
        scope.emitter.capture(capture);
    }
    scope.emitter.push(Operation::Capture {
        capture_tag: 0,
        value: source,
    });
    for (capture_tag, value) in group.values {
        scope
            .emitter
            .push(Operation::Capture { capture_tag, value });
    }
    create_effect(scope, ability, duration, None);
    let operations = scope.emitter.close_block();
    scope.emitter.push(Operation::ForEach {
        collection: leaders,
        item: leader,
        maximum: 1,
        authority: IterationAuthority::FiniteCollection,
        operations,
    });
    Ok(())
}

/// Battlefield abilities bind their source as a permanent recipient.
fn fixed_loss_source(lowering: &Lowering, scope: &Scope) -> bool {
    matches!(
        scope.resolution,
        Resolution::Activated | Resolution::Triggered
    ) && lowering
        .zones
        .as_deref()
        .is_none_or(|zones| zones == [crate::AbilityZone::Battlefield])
}

/// "This creature can't be blocked this turn": the contribution reads the
/// source as it was when the effect was created (rule 611.2c).
fn create_unblockable_source(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
) -> Lowered<()> {
    let duration = lowering.field("duration", |lowering| {
        lower_duration(lowering, effect.duration, Some(scope.resolution))
    })?;
    let Some(source) = scope.source_object() else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("the source as an object in this frame"),
        ));
    };
    let tag = if scope.continuous.is_empty() {
        AFFECTED.tag
    } else {
        creation::next(lowering, scope, operation, &[])?.tag
    };
    let ability = scope.ability();
    let capture = CaptureSpec {
        tag,
        kind: CaptureKind::SourceAtCreation,
        value_type: ValueType::Object,
    };
    scope.continuous_repeatable = false;
    scope.continuous.push(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: vec![capture],
        required_capabilities: std::collections::BTreeSet::new(),
        operations: vec![
            Operation::EmitContribution {
                kind: ContributionKind::CantBeBlocked,
                inputs: Vec::new(),
            },
            Operation::Return,
        ],
    });
    scope.emitter.capture(capture);
    scope.emitter.push(Operation::Capture {
        capture_tag: capture.tag,
        value: source,
    });
    let present = source_presence(lowering, scope, effect.duration, &duration)?;
    create_effect(scope, ability, duration, present);
    Ok(())
}

/// Rule 611.2b. A source-departure deadline alone cannot establish that the
/// interval began. Check the exact incarnation as this instruction resolves.
/// Only creation depends on the test. Later instructions remain independent.
/// Whether the conditions are "for as long as you control this", which the
/// engine also holds in the duration of a rule.
pub(super) fn is_source_control(conditions: &[vizier_rules::DurationCondition]) -> bool {
    matches!(
        conditions,
        [vizier_rules::DurationCondition::ObjectControlledBy {
            object: vizier_rules::DurationObject::Source,
            player: vizier_rules::DurationPlayer::EffectController,
        }]
    )
}

pub(super) fn source_presence(
    lowering: &mut Lowering,
    scope: &mut Scope,
    node: &ir::Duration,
    duration: &DurationKind,
) -> Lowered<Option<Register>> {
    if *duration != DurationKind::WhileSource || matches!(node, ir::Duration::UntilEvent(_)) {
        return Ok(None);
    }
    let Some(source) = scope.source_object() else {
        return Err(lowering.field("duration", |lowering| {
            lowering.refuse(
                "Duration",
                node,
                NodeCapability::Binding("source permanent"),
            )
        }));
    };
    let battlefield =
        super::movement::resolve_region(scope, vizier_rules::RegionKind::Battlefield, None);
    let present = scope.emitter.register(ValueType::Bool);
    scope.emitter.require(vizier_rules::Capability::StateQuery);
    scope.emitter.push(Operation::Query {
        out: present,
        kind: vizier_rules::QueryKind::ObjectInRegion,
        inputs: vec![source, battlefield],
    });
    Ok(Some(present))
}

fn create_effect(
    scope: &mut Scope,
    ability: Register,
    duration: DurationKind,
    present: Option<Register>,
) {
    guarded(scope, present, |scope| {
        let out = scope.emitter.register(ValueType::Duration);
        scope.emitter.push(Operation::ConstDuration {
            out,
            value: duration,
        });
        super::operation::apply(
            scope,
            ActionKind::CreateContinuousEffect,
            vec![ability, out],
            1,
        );
    });
}

/// Create only while the source that bounds the effect is still there
/// (rule 611.2a); `source_presence` gives the test.
pub(super) fn guarded(scope: &mut Scope, present: Option<Register>, body: impl FnOnce(&mut Scope)) {
    if present.is_some() {
        scope.emitter.open_block();
    }
    body(scope);
    if let Some(condition) = present {
        let then_operations = scope.emitter.close_block();
        scope.emitter.push(Operation::If {
            condition,
            then_operations,
            else_operations: Vec::new(),
        });
    }
}

/// The replacement decoder binds the target of the tap action to the
/// uninterrupted tapped interval of the source (rule 611.2b). Use its
/// shared program only for this exact sequence on one validated target.
pub(super) fn tapped_interval(program: &ir::Program) -> bool {
    use ir::{
        Instruction::Effect,
        ObjectRef::{Source, Target},
        ObjectSet::One,
        Operation as Op,
    };
    let [
        Effect {
            operation:
                Op::SetTapped {
                    objects:
                        One(Target {
                            slot: ir::TargetSlot(0),
                            index: 0,
                        }),
                    tapped: true,
                },
            ..
        },
        Effect {
            operation:
                Op::CreateContinuousEffect {
                    source: Source,
                    affected:
                        ir::EffectSubjects::Objects(One(Target {
                            slot: ir::TargetSlot(0),
                            index: 0,
                        })),
                    changes,
                    duration:
                        ir::Duration::WhileMatches {
                            object: Source,
                            filter: ir::ObjectFilter::Tapped,
                        },
                    evaluation: ir::EffectEvaluation::LiveObjects,
                },
            ..
        },
    ] = program.instructions.as_slice()
    else {
        return false;
    };
    matches!(changes.as_slice(),[ir::Change::Rule(ir::RuleChange::UntapStep{
        behavior:ir::UntapBehavior::Skip,
        players:ir::PlayerSet::One(ir::PlayerRef::ControllerOf(subject))
    })] if matches!(subject.as_ref(),ir::ObjectRef::Affected))
}

/// A live query cannot be replaced with a locked object. These references
/// name one incarnation supplied by the frame or by an event binding.
fn stable_attack_rule_subject(
    affected: &ir::EffectSubjects,
    evaluation: &ir::EffectEvaluation,
) -> bool {
    matches!(evaluation, ir::EffectEvaluation::Snapshot)
        || matches!(
            affected,
            ir::EffectSubjects::Objects(ir::ObjectSet::One(
                ir::ObjectRef::Source
                    | ir::ObjectRef::Target { .. }
                    | ir::ObjectRef::RecipientObject { .. }
                    | ir::ObjectRef::EventSubject
                    | ir::ObjectRef::EventOther
                    | ir::ObjectRef::BlockPair(_)
                    | ir::ObjectRef::AttachedToCurrentOrLastKnown(_)
            ))
        )
}

/// Create a rule on a specific target as the instruction resolves.
pub(super) fn apply_rule(
    scope: &mut Scope,
    rule: CapturedRuleKind,
    target: Register,
    duration: DurationKind,
) {
    let duration_register = scope.emitter.register(ValueType::Duration);
    scope.emitter.push(Operation::ConstDuration {
        out: duration_register,
        value: duration,
    });
    let rule_register = scope.emitter.register(ValueType::CapturedRule);
    scope.emitter.push(Operation::ConstCapturedRule {
        out: rule_register,
        value: rule,
    });
    super::operation::apply(
        scope,
        ActionKind::CreateRuleEffect,
        vec![rule_register, target, duration_register],
        1,
    );
}

fn check_keyword_loss(
    lowering: &mut Lowering,
    scope: &Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
) -> Lowered<()> {
    let permanent_subject = match effect.affected {
        ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source)) => {
            fixed_loss_source(lowering, scope)
        }
        ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Target { slot, index })) => {
            scope
                .bindings
                .target(slot.0, *index)
                .is_some_and(|target| target.permanent)
        }
        ir::EffectSubjects::Objects(ir::ObjectSet::Targets(slot)) => scope
            .bindings
            .group(slot.0)
            .is_some_and(|group| group.permanent),
        // "That creature" of an event, a combat pair or an attachment.
        ir::EffectSubjects::Objects(ir::ObjectSet::One(object)) => matches!(
            object,
            ir::ObjectRef::EventSubject
                | ir::ObjectRef::EventOther
                | ir::ObjectRef::BlockPair(..)
                | ir::ObjectRef::AttachedTo(..)
                | ir::ObjectRef::AttachedToCurrentOrLastKnown(..)
        ),
        ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
            scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
            kind: ir::ObjectKind::Permanent,
            ..
        }) => true,
        ir::EffectSubjects::Objects(..) | ir::EffectSubjects::Players(..) => false,
    };
    // The loss is a contribution, so it ends as any other change does.
    if effect
        .changes
        .iter()
        .any(|change| matches!(change, ir::Change::LosesAbility(..)))
        && !(matches!(effect.evaluation, ir::EffectEvaluation::Snapshot) && permanent_subject)
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("keyword loss by an object that is not a permanent"),
        ));
    }
    Ok(())
}

/// The changes of an effect. Card types an effect adds in a row are one
/// contribution (rule 205.1b, 613.1d).
fn lower_changes(
    lowering: &mut Lowering,
    scope: &mut Scope,
    changes: &[ir::Change],
    subject: Option<&ir::ObjectRef>,
    controller_untap: bool,
) -> Lowered<Vec<Change>> {
    let added = |change: &ir::Change| matches!(change, ir::Change::AddCardType(..));
    // The changes of one effect apply together, so a new subtype can need
    // one of the card types that the same effect sets (rule 205.3d).
    let mut changes = changes.to_vec();
    changes.sort_by_key(|change| {
        !matches!(
            change,
            ir::Change::SetCardTypes(..) | ir::Change::ReplaceCardTypes(..)
        )
    });
    let changes = changes.as_slice();
    let mut groups: Vec<&[ir::Change]> = Vec::new();
    let mut start = 0;
    while start < changes.len() {
        let subtype = usize::from(matches!(changes[start], ir::Change::Subtypes(_)));
        let length = if added(&changes[start]) || subtype == 1 {
            subtype
                + changes[start + subtype..]
                    .iter()
                    .take_while(|change| added(change))
                    .count()
        } else {
            1
        };
        groups.push(&changes[start..start + length]);
        start += length;
    }
    let changes = lowering.each("changes", &groups, |lowering, group| match group {
        [change @ ir::Change::LosesAbility(operand)] if chosen_ability(operand) => {
            let Some(keyword) = scope.chosen_keyword.take() else {
                return Err(lowering.refuse(
                    "Change",
                    change,
                    NodeCapability::Engine("ability that no choice of this resolution names"),
                ));
            };
            Ok(vec![keyword_loss_change(scope, keyword)])
        }
        [ir::Change::LosesAbility(operand)] => lowering.field("LosesAbility", |lowering| {
            super::keyword::removed_set(lowering, operand).map(|keywords| {
                keywords
                    .into_iter()
                    .map(|keyword| keyword_loss_change(scope, keyword))
                    .gather::<Vec<_>>()
            })
        }),
        [first @ ir::Change::AddCardType(..), ..] => added_types(lowering, first, group, None),
        [first @ ir::Change::Subtypes(edit), types @ ..] => {
            let edit = lowering.field("Subtypes", |lowering| {
                super::subtype_change::lower(lowering, edit)
            })?;
            let edit = super::subtype_change::beside(edit, changes);
            if let super::subtype_change::Edit::Land(lands) = &edit {
                if !types.is_empty() || lands.len() != 1 {
                    return Err(lowering.refuse(
                        "Change",
                        first,
                        NodeCapability::Slot("single basic land replacement"),
                    ));
                }
                let value = scope.emitter.constant(i64::from(lands[0].runtime_bit()));
                Ok(vec![Change {
                    kind: Emission::Contribution(if controller_untap {
                        ContributionKind::SetBasicLandTypeUntilControllerUntap
                    } else {
                        ContributionKind::SetBasicLandType
                    }),
                    values: vec![value],
                    constants: None,
                }])
            } else {
                added_types(lowering, first, types, Some(&edit))
            }
        }
        [change, ..] if super::chosen::reads_color(change) && scope.chosen_color.is_some() => {
            let color = scope.chosen_color.expect("guarded");
            super::listed_choice::read(scope, color);
            Ok(vec![multiple::chosen_color_change(change, color)])
        }
        [change @ ir::Change::GrantKeyword(word)] if super::keyword::companion(word).is_some() => {
            multiple::keyword_instance(lowering, scope, change, word)
        }
        [change @ ir::Change::GrantKeyword(word)]
            if super::keyword::color_protection(word).is_some() =>
        {
            multiple::color_protection(lowering, scope, change, word).map(|change| vec![change])
        }
        [change @ ir::Change::GrantKeyword(word)]
            if super::keyword::colors_of_object(word).is_some() =>
        {
            let object = super::keyword::colors_of_object(word).expect("guarded");
            multiple::object_color_protection(lowering, scope, change, object)
                .map(|change| vec![change])
        }
        [change @ ir::Change::GrantKeyword(word)]
            if super::keyword::granted_quality(word).is_some() =>
        {
            multiple::protection_instance(lowering, scope, change, word)
        }
        [change, ..] => match characteristic::lower(lowering, scope, change) {
            Some(contributions) => contributions,
            None => lower_change(lowering, scope, change, subject).map(|change| vec![change]),
        },
        [] => Err(Refused),
    })?;
    Ok(changes.into_iter().flatten().gather())
}

/// Types an effect adds in addition to the object's others (rule 205.1b):
/// one contribution of their runtime bits that keeps the existing types.
fn added_types(
    lowering: &mut Lowering,
    first: &ir::Change,
    group: &[ir::Change],
    edit: Option<&super::subtype_change::Edit>,
) -> Lowered<Vec<Change>> {
    let mut mask = 0u8;
    for change in group {
        let ir::Change::AddCardType(kind) = change else {
            return Err(lowering.refuse("Change", change, NodeCapability::Lowering));
        };
        let Some(kind) = super::vocabulary::permanent_type(kind) else {
            return Err(lowering.refuse("Change", first, NodeCapability::Slot("card type")));
        };
        mask |= kind.runtime_bit();
    }
    let Some(operands) = super::subtype_change::contributions(edit, mask) else {
        return Err(lowering.refuse(
            "Change",
            first,
            NodeCapability::Slot("characteristic subtype"),
        ));
    };
    Ok(operands
        .into_iter()
        .map(|constants| Change {
            kind: Emission::Contribution(ContributionKind::ChangeCardTypes),
            values: Vec::new(),
            constants: Some(constants.to_vec()),
        })
        .gather())
}

// Rule 107.1b floors a computed bonus. A literal penalty keeps its sign.
fn pump_amount(lowering: &mut Lowering, scope: &mut Scope, expr: &ir::Expr) -> Lowered<Register> {
    if values::single_stat(expr) {
        values::nonnegative(lowering, scope, expr)
    } else {
        values::lower_int(lowering, scope, expr)
    }
}

fn double_axes(stats: &ir::DoubledStats, times: &ir::Expr) -> Option<(bool, bool)> {
    if !matches!(times, ir::Expr::Constant(1) | ir::Expr::AnnouncedX) {
        return None;
    }
    Some(match stats {
        ir::DoubledStats::Power => (true, false),
        ir::DoubledStats::Toughness => (false, true),
        ir::DoubledStats::PowerAndToughness => (true, true),
    })
}

fn lower_double(
    lowering: &mut Lowering,
    scope: &mut Scope,
    change: &ir::Change,
    subject: Option<&ir::ObjectRef>,
    stats: &ir::DoubledStats,
    times: &ir::Expr,
) -> Lowered<Change> {
    let Some((power, toughness)) = double_axes(stats, times) else {
        return Err(lowering.refuse(
            "Change",
            change,
            NodeCapability::Engine("this doubling count"),
        ));
    };
    // Read each stat once, in the same snapshot. The set path binds
    // its own object for each iteration (rules 107.1b and 611.2c).
    let object = if let Some(object) = subject {
        object
    } else if scope.affected_item.is_some() {
        &ir::ObjectRef::Affected
    } else {
        return Err(lowering.refuse(
            "Change",
            change,
            NodeCapability::Binding("affected object for doubling"),
        ));
    };
    let mut axis = |active: bool, property: ir::Property| -> Lowered<Register> {
        if !active {
            return Ok(scope.emitter.constant(0));
        }
        let expr = ir::Expr::ObjectProperty {
            object: object.clone(),
            property: property.clone(),
            information: ir::Information::CurrentOrLastKnown,
        };
        if matches!(times, ir::Expr::AnnouncedX) {
            // An additive modifier contributes the original stat
            // multiplied by (2^X - 1). At X = 0 it contributes zero.
            let factor = ir::Expr::Exponentiate(
                Box::new(ir::Expr::Constant(2)),
                Box::new(ir::Expr::AnnouncedX),
            );
            let delta = ir::Expr::Subtract(Box::new(factor), Box::new(ir::Expr::Constant(1)));
            let bonus = ir::Expr::Multiply(Box::new(expr), Box::new(delta));
            return values::lower_int(lowering, scope, &bonus);
        }
        values::object_property::lower(lowering, scope, &expr, object, &property)
    };
    let p = axis(power, ir::Property::Power)?;
    let t = axis(toughness, ir::Property::Toughness)?;
    scope.keyword_actions.insert("Double");
    Ok(Change {
        kind: Emission::Contribution(ContributionKind::ModifyPowerToughness),
        values: vec![p, t],
        constants: None,
    })
}

fn grant_chosen_landwalk(
    lowering: &mut Lowering,
    scope: &mut Scope,
    change: &ir::Change,
) -> Lowered<Change> {
    let answer = scope.chosen_basic_land.ok_or_else(|| {
        lowering.refuse(
            "Change",
            change,
            NodeCapability::Binding("landwalk without a resolved basic land type"),
        )
    })?;
    super::listed_choice::read(scope, answer);
    Ok(Change {
        kind: Emission::Captured(ContributionKind::GrantChosenLandwalk),
        values: vec![answer],
        constants: None,
    })
}

fn produced_mana_color(
    lowering: &mut Lowering,
    scope: &Scope,
    change: &ir::Change,
    subject: Option<&ir::ObjectRef>,
    mode: &ir::ChangeMode,
    production: u32,
) -> Lowered<Change> {
    let Some((_, kind)) = scope.produced_color.filter(|(result, _)| {
        *result == production
            && Some(*result) != scope.result
            && matches!(mode, ir::ChangeMode::Set)
            && matches!(subject, Some(ir::ObjectRef::Source))
            && scope.mana_productions == 1
            && scope.final_step
    }) else {
        return Err(lowering.refuse(
            "Change",
            change,
            NodeCapability::Binding("color of a single mana production"),
        ));
    };
    Ok(Change {
        kind: Emission::Contribution(ContributionKind::SetColor),
        values: vec![kind],
        constants: None,
    })
}

/// The power and toughness that a pump adds.
fn lower_pump(
    lowering: &mut Lowering,
    scope: &mut Scope,
    subject: Option<&ir::ObjectRef>,
    power: &ir::Expr,
    toughness: &ir::Expr,
) -> Lowered<Change> {
    // Literal modifiers need no scalar captures. The contribution
    // carries their values independently of later instructions.
    if (scope.before_delay || scope.pending_registration)
        && let (ir::Expr::Constant(power), ir::Expr::Constant(toughness)) = (power, toughness)
    {
        return Ok(Change {
            kind: Emission::Contribution(ContributionKind::ModifyPowerToughness),
            values: Vec::new(),
            constants: Some(vec![*power, *toughness]),
        });
    }
    // The scheduler's public capture contract permits this exact
    // snapshot: a target's power floored at zero, and literal zero.
    if scope.before_delay
        && matches!(toughness, ir::Expr::Constant(0))
        && let Some(target @ ir::ObjectRef::Target { slot, index }) = subject
        && matches!(power, ir::Expr::ObjectProperty {
            object: ir::ObjectRef::Target { slot: other, index: other_index },
            property: ir::Property::Power,
            information: ir::Information::CurrentOrLastKnown,
        } if slot.0 == other.0 && index == other_index)
    {
        let raw = lowering.field("power", |lowering| {
            values::object_property::lower(lowering, scope, power, target, &ir::Property::Power)
        })?;
        let zero = scope.emitter.constant(0);
        let nonnegative = scope.emitter.register(ValueType::Int);
        scope.emitter.push(Operation::CheckedSubtractFloorZero {
            out: nonnegative,
            left: raw,
            right: zero,
        });
        return Ok(Change {
            kind: Emission::Contribution(ContributionKind::ModifyPowerToughness),
            values: vec![nonnegative, zero],
            constants: None,
        });
    }
    let power = lowering.field("power", |lowering| pump_amount(lowering, scope, power));
    let toughness = lowering.field("toughness", |lowering| {
        pump_amount(lowering, scope, toughness)
    });
    Ok(Change {
        kind: Emission::Contribution(ContributionKind::ModifyPowerToughness),
        values: vec![power?, toughness?],
        constants: None,
    })
}

/// A characteristic change and the values it reads, lowered where the
/// spell resolves.
fn lower_change(
    lowering: &mut Lowering,
    scope: &mut Scope,
    change: &ir::Change,
    subject: Option<&ir::ObjectRef>,
) -> Lowered<Change> {
    match change {
        ir::Change::Pump { power, toughness } => {
            lower_pump(lowering, scope, subject, power, toughness)
        }
        ir::Change::DoubleStats { stats, times } => {
            lower_double(lowering, scope, change, subject, stats, times)
        }
        ir::Change::SetBasePowerToughness {
            power: Some(power),
            toughness: Some(toughness),
        } => {
            let power = lowering.field("power", |lowering| {
                values::lower_int(lowering, scope, power)
            });
            let toughness = lowering.field("toughness", |lowering| {
                values::lower_int(lowering, scope, toughness)
            });
            Ok(Change {
                kind: Emission::Contribution(ContributionKind::SetBasePowerToughness),
                values: vec![power?, toughness?],
                constants: None,
            })
        }
        ir::Change::SetBasePowerToughness {
            power: Some(power),
            toughness: None,
        } => Ok(Change {
            kind: Emission::Contribution(ContributionKind::SetBasePower),
            values: vec![lowering.field("power", |lowering| {
                values::lower_int(lowering, scope, power)
            })?],
            constants: None,
        }),
        ir::Change::SetBasePowerToughness {
            power: None,
            toughness: Some(toughness),
        } => Ok(Change {
            kind: Emission::Contribution(ContributionKind::SetBaseToughness),
            values: vec![lowering.field("toughness", |lowering| {
                values::lower_int(lowering, scope, toughness)
            })?],
            constants: None,
        }),
        ir::Change::SetBasePowerToughness {
            power: None,
            toughness: None,
        } => Err(lowering.refuse(
            "Change",
            change,
            NodeCapability::Slot("one base characteristic"),
        )),
        ir::Change::ColorOfMana { mode, mana } => {
            produced_mana_color(lowering, scope, change, subject, mode, mana.0)
        }
        ir::Change::Colors { mode, colors } => {
            color_set::lower(lowering, scope, change, mode, colors)
        }
        ir::Change::SwitchPowerToughness => Ok(Change {
            kind: Emission::Contribution(ContributionKind::SwitchPowerToughness),
            values: Vec::new(),
            constants: None,
        }),
        ir::Change::SetName(name) if !name.trim().is_empty() => {
            lowering.card_names.insert(name.clone());
            let hash = vizier_content_magic::semantic_descriptor_hash(
                vizier_rules::SemanticNamespace::CardName,
                name,
            );
            Ok(Change {
                kind: Emission::Contribution(ContributionKind::SetCardName),
                values: Vec::new(),
                constants: Some(
                    hash.0
                        .as_chunks::<8>()
                        .0
                        .iter()
                        .map(|bytes| i64::from_le_bytes(*bytes))
                        .collect(),
                ),
            })
        }
        ir::Change::GrantAbility(ability)
            if matches!(ability.as_ref(), ir::Ability::Enchant { .. }) =>
        {
            multiple::enchant_grant(lowering, scope, change, ability)
        }
        ir::Change::GrantAbility(ability)
            if matches!(
                unscoped(ability),
                ir::Ability::Replacement { .. } | ir::Ability::Conditional { .. }
            ) && triggered_grant::is_rule(lowering, ability)
                || matches!(unscoped(ability), ir::Ability::Conditional { .. })
                    && triggered_grant::is_modifier(lowering, ability) =>
        {
            triggered_grant::lower(lowering, scope, change, ability)
        }
        ir::Change::GrantAbility(ability)
            if matches!(ability.as_ref(), ir::Ability::Static { .. }) =>
        {
            // A rule about its holder is an ordinary granted instance. The
            // other static abilities are upgrades of the source.
            // A granted change of power and toughness is an instance too,
            // where the grant is not an upgrade of the source.
            if triggered_grant::is_rule(lowering, ability)
                || scope.static_instance && triggered_grant::is_modifier(lowering, ability)
            {
                triggered_grant::lower(lowering, scope, change, ability)
            } else {
                upgrade::grant(lowering, scope, change, subject, ability)
            }
        }
        ir::Change::GrantAbility(ability) if multiple::of_card(ability) => {
            multiple::card_grant(lowering, scope, change, ability)
        }
        ir::Change::GrantAbility(ability)
            if matches!(ability.as_ref(), ir::Ability::Activated { .. }) =>
        {
            multiple::activated_grant(lowering, scope, change, ability)
        }
        // A casting keyword is a static ability of its card, not a trigger.
        ir::Change::GrantAbility(ability)
            if triggered_grant::is_triggered(ability)
                && super::casting_grant::read(ability).is_none() =>
        {
            if subject.is_some_and(|object| triggered_grant::is_cast_spell(scope, object)) {
                triggered_grant::recorded(lowering, scope, change, ability)
            } else {
                triggered_grant::lower(lowering, scope, change, ability)
            }
        }
        ir::Change::GrantAbility(ability) if super::casting_grant::read(ability).is_some() => {
            match super::casting_grant::read(ability) {
                Some(grant) => multiple::casting_grant(lowering, scope, change, grant),
                None => unreachable!("the guard read a casting ability"),
            }
        }
        ir::Change::GainAbilitiesOf { .. } => {
            let Some((donor, color)) = super::acquired::snapshot(change, scope) else {
                return Err(super::acquired::refusal(lowering, change));
            };
            Ok(Change {
                kind: Emission::Contribution(
                    ContributionKind::GrantActivatedAbilitiesFromPermanent,
                ),
                values: vec![objects::as_target(scope, donor)],
                constants: Some(vec![i64::from(color)]),
            })
        }
        ir::Change::GrantKeyword(ir::Keyword::Landwalk(filter))
            if matches!(
                filter.as_ref(),
                ir::ObjectFilter::Chosen(ir::ValueKind::LandType | ir::ValueKind::BasicLandType)
            ) =>
        {
            grant_chosen_landwalk(lowering, scope, change)
        }
        ir::Change::GrantKeyword(..) | ir::Change::GrantAbility(..) | ir::Change::ChosenAbility => {
            let keyword = if let ir::Change::GrantKeyword(keyword) = change {
                lowering.field("GrantKeyword", |lowering| {
                    super::keyword::marker(lowering, keyword)
                })?
            } else if let ir::Change::GrantAbility(ability) = change {
                lowering.field("GrantAbility", |lowering| {
                    granted_keyword_ability(lowering, ability)
                })?
            } else {
                scope.chosen_keyword.take().ok_or_else(|| {
                    lowering.refuse(
                        "Change",
                        change,
                        NodeCapability::Engine("ability that no choice of this resolution names"),
                    )
                })?
            };
            if !scope.keywords.contains(&keyword) {
                scope.keywords.push(keyword);
            }
            // A linked schedule takes only the target. Put a fixed keyword
            // in its contribution so the schedule never captures a tag for it.
            if scope.before_delay {
                return Ok(Change {
                    kind: Emission::Contribution(ContributionKind::GrantKeyword),
                    values: Vec::new(),
                    constants: Some(vec![keyword.runtime_tag()]),
                });
            }
            Ok(Change {
                kind: Emission::Contribution(ContributionKind::GrantKeyword),
                values: vec![scope.emitter.constant(keyword.runtime_tag())],
                constants: None,
            })
        }
        ir::Change::LosesAbility(operand) => {
            let keyword = lowering.field("LosesAbility", |lowering| {
                super::keyword::removed(lowering, operand)
            })?;
            Ok(keyword_loss_change(scope, keyword))
        }
        // One reader for every new controller. The player is read once, when
        // the effect is created, so a later change of the reference (the
        // source leaves or changes control) does not move it (rule 611.2c).
        ir::Change::SetController(player) => {
            let controller = lowering.field("SetController", |lowering| {
                if let ir::PlayerRef::OneOf(set) = player {
                    players::chosen(lowering, scope, player, set)
                } else {
                    let other = player;
                    players::lower_player(lowering, scope, other)
                }
            })?;
            let controller = objects::as_target(scope, controller);
            Ok(Change {
                kind: Emission::Contribution(ContributionKind::SetControllerToCapturedPlayer),
                values: vec![controller],
                constants: None,
            })
        }
        ir::Change::Rule(rule) => {
            if let Some(act) = super::rule_change::timed::prohibited_act(lowering, rule) {
                return Ok(Change {
                    kind: Emission::Prohibition(act),
                    values: Vec::new(),
                    constants: None,
                });
            }
            if let Some((kind, constants)) = super::rule_change::timed::restriction(lowering, rule)
            {
                return Ok(Change {
                    kind: Emission::Restriction(kind),
                    values: Vec::new(),
                    constants: Some(constants),
                });
            }
            let temporary = lowering.field("Rule", |lowering| {
                super::rule_change::temporary(lowering, rule)
            })?;
            match temporary {
                Temporary::IgnoreDefender => Ok(Change {
                    kind: Emission::Contribution(ContributionKind::CanAttackAsThoughNoDefender),
                    values: Vec::new(),
                    constants: None,
                }),
                Temporary::UnblockableByWalls => Ok(Change {
                    kind: Emission::Restriction(RestrictionKind::CantBeBlockedByWalls),
                    values: Vec::new(),
                    constants: None,
                }),
                Temporary::Unblockable => Ok(Change {
                    kind: Emission::Contribution(ContributionKind::CantBeBlocked),
                    values: Vec::new(),
                    constants: None,
                }),
                Temporary::Block
                | Temporary::CantAttack
                | Temporary::CantRegenerate
                | Temporary::CantPreventOrRedirectDamage
                | Temporary::NoCombatDamageAssignment
                | Temporary::Attack
                | Temporary::BlockSource
                | Temporary::RequireBlockSource
                | Temporary::RequireBlock
                | Temporary::RequireAttackController
                | Temporary::RequireAttackOther
                | Temporary::SkipUntap
                | Temporary::SkipOwnUntap
                | Temporary::Goad => {
                    Err(lowering.refuse("Change", change, NodeCapability::Slot("rule effect")))
                }
            }
        }
        ir::Change::RemoveAllAbilities => Ok(Change {
            kind: Emission::AbilityLoss,
            values: Vec::new(),
            constants: None,
        }),
        // The type that an earlier instruction of this resolution chose.
        ir::Change::ChosenType { kind, mode } => super::listed_choice::chosen_type(
            lowering, scope, change, *kind, mode,
        )
        .map(|(kind, value)| Change {
            kind: Emission::Captured(kind),
            values: vec![value],
            constants: None,
        }),
        ir::Change::Primitive { .. }
        | ir::Change::PlayerRule(..)
        | ir::Change::AllCreatureTypes
        | ir::Change::ChosenColor { .. }
        | ir::Change::AddCardType(..)
        | ir::Change::RemoveCardType(..)
        | ir::Change::AddSupertype(..)
        | ir::Change::Subtypes(..)
        | ir::Change::SetCardTypes(..)
        | ir::Change::RemoveSupertype(..)
        | ir::Change::EntersWithCounters { .. }
        | ir::Change::SpellCost(..)
        | ir::Change::CantBeCountered
        | ir::Change::ActivationRule(..)
        | ir::Change::SetLandType(..)
        | ir::Change::CopyOf { .. }
        | ir::Change::AddEnchantmentType(..)
        | ir::Change::SetName(..)
        | ir::Change::ReplaceWord { .. }
        | ir::Change::Continuing { .. }
        | ir::Change::Copiable(..)
        | ir::Change::LandTypes { .. }
        | ir::Change::CreatureTypesOf { .. }
        | ir::Change::GrantAbilityIfAbsent(..)
        | ir::Change::AddNames(..)
        | ir::Change::ColorlessDamageSource
        | ir::Change::TextOf { .. }
        | ir::Change::Incorporate(..)
        | ir::Change::ChosenName
        | ir::Change::ReplaceCardTypes(..) => Err(lowering.refuse(
            "Change",
            change,
            crate::oracle_node::acquired::unread(change),
        )),
    }
}

#[test]
fn set_name_contribution_uses_registered_semantic_name() {
    let mut lowering = Lowering::default();
    let mut scope = Scope::default();
    let name = "Mileva, the Stalwart";
    let change = lower_change(
        &mut lowering,
        &mut scope,
        &ir::Change::SetName(name.into()),
        None,
    )
    .unwrap();
    let group = capture_group(&[change], true, AFFECTED);
    let expected = vizier_content_magic::semantic_descriptor_hash(
        vizier_rules::SemanticNamespace::CardName,
        name,
    );
    assert_eq!(
        vizier_content_magic::decode_static_operation(&group.programs[0]).unwrap(),
        vizier_content_magic::StaticOperation::SetCardName(expected)
    );
    assert!(lowering.card_names.contains(name));
    assert!(
        lower_change(
            &mut lowering,
            &mut scope,
            &ir::Change::SetName(" ".into()),
            None
        )
        .is_err()
    );
}

/// "Loses your choice of ...": the ability that an earlier choice of this
/// resolution names (rule 608.2d).
fn chosen_ability(operand: &ir::Operand) -> bool {
    matches!(operand, ir::Operand::Term { family, form, operands }
        if family == "CheckHasable" && form == "TheChosenAbility" && operands.is_empty())
}

fn keyword_loss_change(scope: &mut Scope, keyword: crate::GrantedKeyword) -> Change {
    if !scope.keywords.contains(&keyword) {
        scope.keywords.push(keyword);
    }
    Change {
        kind: Emission::Contribution(ContributionKind::RemoveKeyword),
        values: vec![scope.emitter.constant(keyword.runtime_tag())],
        constants: None,
    }
}

/// Only abilities represented by the engine's keyword contribution belong
/// here. Other abilities require an independently linked ability definition.
pub(super) fn granted_keyword_ability(
    lowering: &mut Lowering,
    ability: &ir::Ability,
) -> Lowered<crate::GrantedKeyword> {
    if let ir::Ability::WithPresentation { ability, .. } = ability {
        return lowering.field("ability", |lowering| {
            granted_keyword_ability(lowering, ability)
        });
    }
    if let ir::Ability::Keyword(keyword) = ability {
        return lowering.field("Keyword", |lowering| {
            super::keyword::marker(lowering, keyword)
        });
    }
    super::mechanic::granted_keyword(lowering, ability)
}

fn contribution_duration(
    lowering: &mut Lowering,
    effect: &Effect<'_>,
    resolution: Resolution,
) -> Lowered<DurationKind> {
    // A departure deadline starts even if the named source left before
    // resolution. Only a continuing condition requires an initial test.
    if matches!(resolution, Resolution::Activated | Resolution::Triggered)
        && let ir::Duration::UntilEvent(event) = effect.duration
        && matches!(
            event.as_ref(),
            ir::EventSpec::Object {
                event: ir::ObjectEvent::LeavesBattlefield,
                objects: ir::ObjectFilter::SameObject(ir::ObjectRef::Source)
            }
        )
    {
        return Ok(DurationKind::WhileSource);
    }
    if matches!(
        resolution,
        Resolution::Spell | Resolution::Activated | Resolution::Triggered
    ) && matches!(effect.evaluation, ir::EffectEvaluation::Snapshot)
        && let Some(condition) =
            super::duration::fact_on_affected(lowering, effect.affected, effect.duration)
    {
        return condition.map(|condition| DurationKind::WhileConditions(vec![condition]));
    }
    // This deployed contribution derives the deadline from its captured
    // target at creation. The duration slot below is the protocol placeholder.
    if let ir::Duration::UntilNextUntapStep(ir::PlayerRef::ControllerOf(object)) = effect.duration
        && matches!(
            object.as_ref(),
            ir::ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0
            }
        )
        && matches!(
            effect.affected,
            ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0
            }))
        )
        && matches!(effect.changes, [ir::Change::Subtypes(ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Land(types)))] if types.len() == 1)
        && matches!(effect.evaluation, ir::EffectEvaluation::Snapshot)
        && matches!(resolution, Resolution::Activated | Resolution::Triggered)
    {
        return Ok(DurationKind::UntilNextStep {
            player: vizier_rules::DurationPlayer::EffectController,
            step: vizier_rules::DurationStep::Upkeep,
        });
    }
    // The affected-object duration operand refers to target zero.
    // Do not rebind it to a different group or to a changing set.
    if matches!(effect.duration, ir::Duration::Either(_))
        && resolution == Resolution::Activated
        && matches!(
            effect.affected,
            ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0
            }))
        )
        && matches!(effect.evaluation, ir::EffectEvaluation::Snapshot)
        && let Some(parts) = super::duration::conditions(effect.duration)
    {
        return Ok(DurationKind::WhileConditions(parts));
    }
    lower_duration(lowering, effect.duration, Some(resolution))
}

const LATER_EVENT: NodeCapability = NodeCapability::Engine("duration that a later event ends");

/// A continuous contribution gets the source of its stack ability. A
/// separately captured rule has no such interval binding here.
pub(super) fn lower_duration(
    lowering: &mut Lowering,
    duration: &ir::Duration,
    contribution: Option<Resolution>,
) -> Lowered<DurationKind> {
    match duration {
        ir::Duration::EndOfTurn => Ok(DurationKind::UntilEndOfTurn),
        ir::Duration::EndOfCombat => Ok(DurationKind::UntilEndOfCombat),
        // Rule 611.2a. A resolving effect without an expiry lasts for
        // the rest of the game. Its captured objects still obey 400.7.
        ir::Duration::Indefinite => Ok(DurationKind::Permanent),
        ir::Duration::UntilNextTurn(ir::PlayerRef::AbilityController) => {
            Ok(DurationKind::UntilNextTurn {
                player: vizier_rules::DurationPlayer::EffectController,
            })
        }
        ir::Duration::UntilNext {
            point: ir::TurnPoint::UpkeepBegins,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        } => Ok(DurationKind::UntilNextStep {
            player: vizier_rules::DurationPlayer::EffectController,
            step: vizier_rules::DurationStep::Upkeep,
        }),
        // Rules 514.2 and 611.2a. Cleanup ends effects simultaneously
        // with removing marked damage. This deadline skips the current turn.
        ir::Duration::UntilEndOfNextTurn(ir::PlayerRef::AbilityController) => {
            Ok(DurationKind::UntilNextStep {
                player: vizier_rules::DurationPlayer::EffectController,
                step: vizier_rules::DurationStep::Cleanup,
            })
        }
        ir::Duration::UntilEndOfNextUpkeep(ir::PlayerRef::AbilityController) => {
            Ok(DurationKind::UntilNextStep {
                player: vizier_rules::DurationPlayer::EffectController,
                step: vizier_rules::DurationStep::UpkeepEnd,
            })
        }
        // Rule 611.2b. The engine admits this interval only if the source
        // is live and tapped as the effect resolves, and tracks that tap.
        ir::Duration::WhileMatches {
            object: ir::ObjectRef::Source,
            filter: ir::ObjectFilter::Tapped,
        } if matches!(
            contribution,
            Some(Resolution::Activated | Resolution::Triggered)
        ) =>
        {
            Ok(DurationKind::WhileSourceRemainsTapped)
        }
        // The controller is the controller of the resolving ability, even
        // if the source has changed hands by then (rules 109.5, 611.2b).
        ir::Duration::WhileControlled {
            player: ir::PlayerRef::AbilityController,
            object: ir::ObjectRef::Source,
        } if matches!(
            contribution,
            Some(Resolution::Activated | Resolution::Triggered)
        ) =>
        {
            Ok(DurationKind::WhileConditions(vec![
                vizier_rules::DurationCondition::ObjectControlledBy {
                    object: vizier_rules::DurationObject::Source,
                    player: vizier_rules::DurationPlayer::EffectController,
                },
            ]))
        }
        ir::Duration::WhileOnBattlefield(ir::ObjectRef::Source)
            if matches!(
                contribution,
                Some(Resolution::Activated | Resolution::Triggered)
            ) =>
        {
            Ok(DurationKind::WhileSource)
        }
        // Rule 611.2b. A counter on the affected object alone bounds this
        // interval, but the engine ties a conditional interval to the
        // source of the effect, which can leave first.
        ir::Duration::WhileMatches {
            object: ir::ObjectRef::Affected | ir::ObjectRef::Target { .. },
            filter: ir::ObjectFilter::Counters { .. },
        } => Err(lowering.refuse(
            "Duration",
            duration,
            NodeCapability::Engine("counter interval that outlives its source"),
        )),
        ir::Duration::UntilEvent(event) => super::duration::occurrence(event)
            .map(DurationKind::UntilOccurrence)
            .ok_or_else(|| lowering.refuse("Duration", duration, LATER_EVENT)),
        // The effect ends by the card that the ability exiled from the hand;
        // of another source no card in exile is known.
        ir::Duration::UntilCast(ir::ObjectRef::Source)
            if contribution == Some(Resolution::Activated)
                && lowering.zones.as_deref() == Some(&[crate::AbilityZone::Hand]) =>
        {
            Ok(DurationKind::UntilOccurrence(
                vizier_rules::DurationEvent::SourceCardCastFromExile,
            ))
        }
        ir::Duration::UntilCast(..) => Err(lowering.refuse("Duration", duration, LATER_EVENT)),
        // Every engine duration starts as the effect is created.
        ir::Duration::DuringNextTurn(..) => Err(lowering.refuse(
            "Duration",
            duration,
            NodeCapability::Engine("duration that starts on a later turn"),
        )),
        // No engine duration condition reads the zone of a card.
        ir::Duration::WhileExiled(..) | ir::Duration::WhileAnyExiled(..) => Err(lowering.refuse(
            "Duration",
            duration,
            NodeCapability::Engine("duration condition on an exiled card"),
        )),
        // `DurationPlayer` names the controller of the effect only.
        ir::Duration::UntilNextTurn(..) | ir::Duration::UntilEndOfNextTurn(..) => Err(lowering
            .refuse(
                "Duration",
                duration,
                NodeCapability::Engine("duration that ends on another player's turn"),
            )),
        // A `DurationStep` is a turn's next upkeep or cleanup step.
        ir::Duration::UntilEndOfNextUpkeep(..)
        | ir::Duration::ThroughNextTurn
        | ir::Duration::EndOfCombatOnNextTurn(..)
        | ir::Duration::ExtraTurn(..)
        | ir::Duration::ExtraCombat(..)
        | ir::Duration::UntilNext { .. } => Err(lowering.refuse(
            "Duration",
            duration,
            NodeCapability::Engine("duration that ends at another point of a turn"),
        )),
        // A conditional interval without a tapped source ends with its
        // source (`effect_creation_duration::effect_duration`).
        ir::Duration::WhileMatches {
            object: ir::ObjectRef::Affected | ir::ObjectRef::Target { .. },
            filter: ir::ObjectFilter::Tapped,
        } => Err(lowering.refuse(
            "Duration",
            duration,
            NodeCapability::Engine("tap interval that outlives its source"),
        )),
        // A `DurationCondition` reads a tap, a counter, a controller or a
        // power.
        ir::Duration::WhileMatches {
            filter: ir::ObjectFilter::AttachedTo(..) | ir::ObjectFilter::State(..),
            ..
        }
        | ir::Duration::WhileItMatches(..) => Err(lowering.refuse(
            "Duration",
            duration,
            NodeCapability::Engine("duration condition on an attachment or another state"),
        )),
        ir::Duration::While(condition)
            if matches!(condition.as_ref(), ir::Condition::PlayerState { .. }) =>
        {
            Err(lowering.refuse(
                "Duration",
                duration,
                NodeCapability::Engine("duration condition on a player's state"),
            ))
        }
        ir::Duration::WhilePlayerHasCounter { .. } => Err(lowering.refuse(
            "Duration",
            duration,
            NodeCapability::Engine("duration condition on a player's counters"),
        )),
        ir::Duration::UntilLibraryTopChanges(..) => Err(lowering.refuse(
            "Duration",
            duration,
            NodeCapability::Engine("duration that a library change ends"),
        )),
        ir::Duration::Either(parts)
            if parts
                .iter()
                .any(|part| matches!(part, ir::Duration::UntilLibraryTopChanges(..))) =>
        {
            Err(lowering.refuse(
                "Duration",
                duration,
                NodeCapability::Engine("duration that a library change also ends"),
            ))
        }
        ir::Duration::WhileOnBattlefield(..)
        | ir::Duration::WhileControlled { .. }
        | ir::Duration::WhileMatches { .. }
        | ir::Duration::DuringNextUntapStep(..)
        | ir::Duration::DuringControllersNextUntapStep
        | ir::Duration::Either(..)
        | ir::Duration::UntilPaid { .. }
        | ir::Duration::Primitive { .. }
        | ir::Duration::While(..)
        | ir::Duration::UntilNextUntapStep(..)
        | ir::Duration::WhileFaceUpPlane(..)
        | ir::Duration::WhileCastPermanentMatches { .. }
        | ir::Duration::UntilAnotherExiled { .. }
        | ir::Duration::DuringControllersNextUntapSteps(..)
        | ir::Duration::UntilStateBasedActionsChecked => Err(lowering.refuse(
            "Duration",
            duration,
            NodeCapability::Engine(super::duration::unheld(duration)),
        )),
    }
}

#[cfg(test)]
#[path = "continuous_duration_tests.rs"]
mod duration_tests;

#[cfg(test)]
#[path = "continuous_color_tests.rs"]
mod color_tests;

#[cfg(test)]
#[path = "continuous_snow_tests.rs"]
mod snow_tests;

#[cfg(test)]
#[path = "continuous_switch_tests.rs"]
mod switch_tests;

#[cfg(test)]
#[path = "continuous_single_base_tests.rs"]
mod single_base_tests;

#[cfg(test)]
#[path = "continuous_temp_attack_tests.rs"]
mod temp_attack_subject_tests;

#[cfg(test)]
#[path = "continuous_block_controller_tests.rs"]
mod block_controller_tests;

#[cfg(test)]
#[path = "continuous_independent_tests.rs"]
mod independent_tests;

#[cfg(test)]
#[path = "continuous_life_leader_tests.rs"]
mod life_leader_tests;

#[cfg(test)]
#[path = "continuous_keyword_loss_tests.rs"]
mod keyword_loss_tests;

#[cfg(test)]
#[path = "continuous_grant_tests.rs"]
mod grant_tests;

#[cfg(test)]
#[path = "continuous_land_tests.rs"]
mod land_tests;

/// Rule 611.2c locks the targeted object. The continuous contribution
/// reads its mana value when determining its base power and toughness.
pub(super) fn target_interval(program: &ir::Program) -> Option<super::NodeBody> {
    use crate::compiler_continuous_effect as effects;
    use oracle_ir_grammar::model::mtg_types::CardType;
    if tapped_interval(program) {
        return Some(super::NodeBody::from_program(
            crate::compiler_untap_step::tapped_interval_program(),
        ));
    }
    let [
        ir::Instruction::Effect {
            operation:
                ir::Operation::CreateContinuousEffect {
                    source: ir::ObjectRef::Source,
                    affected:
                        ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Target {
                            slot: ir::TargetSlot(0),
                            index: 0,
                        })),
                    evaluation: ir::EffectEvaluation::Snapshot,
                    duration:
                        ir::Duration::UntilNext {
                            point: ir::TurnPoint::UpkeepBegins,
                            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                        },
                    changes,
                },
            ..
        },
    ] = program.instructions.as_slice()
    else {
        return None;
    };
    let [
        ir::Change::AddCardType(CardType::Artifact),
        ir::Change::AddCardType(CardType::Creature),
        ir::Change::SetBasePowerToughness {
            power: Some(power),
            toughness: Some(toughness),
        },
    ] = changes.as_slice()
    else {
        return None;
    };
    if !target_mana_value(power) || !target_mana_value(toughness) {
        return None;
    }
    let target = crate::EffectRecipient::Target;
    let duration = DurationKind::UntilNextStep {
        player: vizier_rules::DurationPlayer::EffectController,
        step: vizier_rules::DurationStep::Upkeep,
    };
    let mut body = super::NodeBody::from_program(effects::characteristic_program(
        target, duration, None, None, None,
    )?);
    body.continuous = vec![
        effects::captured_card_type_contribution(
            target,
            &[
                crate::PermanentType::Artifact,
                crate::PermanentType::Creature,
            ],
            None,
            crate::CardTypeChangeMode::RetainExisting,
        )?,
        effects::captured_mana_value_power_toughness_contribution(target)?,
    ];
    Some(body)
}

pub(crate) fn target_mana_value(value: &ir::Expr) -> bool {
    matches!(
        value,
        ir::Expr::ObjectProperty {
            object: ir::ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0
            },
            property: ir::Property::ManaValue,
            information: ir::Information::CurrentOrLastKnown,
        }
    )
}

fn require_random_attack(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
) -> Lowered<()> {
    if !scope.final_step
        || !matches!(effect.source, ir::ObjectRef::Source)
        || !matches!(
            effect.affected,
            ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        )
        || !matches!(effect.evaluation, ir::EffectEvaluation::LiveObjects)
        || !matches!(effect.duration, ir::Duration::EndOfCombat)
        || !matches!(
            effect.changes,
            [ir::Change::Rule(ir::RuleChange::RequireCombat {
                action: ir::ObjectAction::Attack(ir::AttackDefenders::Players(ir::PlayerSet::One(
                    ir::PlayerRef::Chosen
                ))),
                amount: ir::RequirementAmount::AtLeast(ir::Expr::Constant(1))
            })]
        )
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("random opponent combat requirement"),
        ));
    }
    scope.random_opponent = false;
    super::operation::apply(
        scope,
        ActionKind::RequireSourceAttackAtRandomOpponent,
        Vec::new(),
        vizier_rules::MAXIMUM_BOUNDED_ITEMS,
    );
    Ok(())
}

fn source_shroud_operand(scope: &mut Scope, effect: &Effect<'_>) -> bool {
    let source_shroud = scope.resolution == Resolution::Activated
        && scope.extent != super::bindings::Extent::Branch
        && scope.emitter.body_is_empty()
        && !scope.final_step
        && matches!(effect.source, ir::ObjectRef::Source)
        && matches!(
            effect.affected,
            ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        )
        && matches!(
            effect.changes,
            [ir::Change::GrantKeyword(ir::Keyword::Shroud)]
        )
        && matches!(effect.duration, ir::Duration::EndOfTurn)
        && matches!(effect.evaluation, ir::EffectEvaluation::Snapshot);
    if scope.source_untap == Some(super::bindings::SourceUntapFact::Shroud)
        && !matches!(
            effect.changes,
            [ir::Change::Rule(ir::RuleChange::UntapStep {
                behavior: ir::UntapBehavior::Skip,
                players: ir::PlayerSet::One(ir::PlayerRef::AbilityController)
            })]
        )
    {
        scope.source_untap = None;
    }
    source_shroud
}

#[path = "countered_land.rs"]
mod countered_land;
use countered_land::countered_land;

/// A permission tied to the object actually moved by a resolution payment.
pub(super) fn paid_exile_cast_permission(operation: &ir::Operation, receipt: u32) -> bool {
    let ir::Operation::CreateContinuousEffect {
        source: ir::ObjectRef::Source,
        affected: ir::EffectSubjects::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
        changes,
        duration: ir::Duration::WhileExiled(until),
        evaluation: ir::EffectEvaluation::LiveObjects,
    } = operation
    else {
        return false;
    };
    let [
        ir::Change::PlayerRule(ir::PlayerRule::PlayPermission {
            cards: ir::ObjectSet::One(card),
            origins,
            action: ir::CardPlayAction::CastSpell,
            filter: ir::ObjectFilter::Any,
            terms: None,
            cast_effects: None,
            counter_payment: None,
        }),
    ] = changes.as_slice()
    else {
        return false;
    };
    let paid = |object: &ir::ObjectRef| {
        matches!(object,
        ir::ObjectRef::Query { objects, index: 0 } if matches!(objects.as_ref(),
            ir::ObjectSet::CostObjects { payment: ir::PaymentRef::Resolution(id), component,
                view: ir::CostObjectView::Performed, phase: ir::ObjectPhase::After }
                if id.0 == receipt && component.as_slice() == [0]))
    };
    matches!(origins.0.as_slice(), [ir::EventZone::Exile]) && paid(card) && paid(until)
}

/// Read one temporary control or haste change for the grouped-target consumer.
pub(super) fn counter_control_change(
    scope: &Scope,
    operation: &ir::Operation,
) -> Option<super::bindings::CounterControl> {
    use super::bindings::CounterControl as Stage;
    let ir::Operation::CreateContinuousEffect {
        source,
        affected,
        changes,
        duration,
        evaluation,
    } = operation
    else {
        return None;
    };
    let (control, next) = if let Some(Stage::Counters { control }) = scope.counter_control {
        if !matches!(
            changes.as_slice(),
            [ir::Change::SetController(ir::PlayerRef::AbilityController)]
        ) {
            return None;
        }
        (control, Stage::Control { control })
    } else if let Some(Stage::Untapped { control }) = scope.counter_control {
        if !scope.final_step
            || !matches!(
                changes.as_slice(),
                [ir::Change::GrantKeyword(ir::Keyword::Haste)]
            )
        {
            return None;
        }
        (control, Stage::Complete)
    } else {
        return None;
    };
    (matches!(source, ir::ObjectRef::Source)
        && matches!(affected, ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Target { slot, index: 0 })) if slot.0 == control)
        && matches!(duration, ir::Duration::EndOfTurn)
        && matches!(evaluation, ir::EffectEvaluation::Snapshot)).then_some(next)
}

#[path = "damage_history.rs"]
pub(super) mod damage_history;

#[path = "continuous_upgrade.rs"]
mod upgrade;

#[path = "continuous_aura_return.rs"]
mod aura_return;
pub(super) use aura_return::aura_return_fact;

#[cfg(test)]
#[path = "continuous_announced_double_tests.rs"]
mod announced_double_tests;

#[cfg(test)]
mod explicit_double_tests {
    use super::*;
    #[test]
    fn explicit_double_axes_and_unsupported_counts() {
        let once = ir::Expr::Constant(1);
        assert_eq!(
            double_axes(&ir::DoubledStats::Power, &once),
            Some((true, false))
        );
        assert_eq!(
            double_axes(&ir::DoubledStats::Toughness, &once),
            Some((false, true))
        );
        assert_eq!(
            double_axes(&ir::DoubledStats::PowerAndToughness, &once),
            Some((true, true))
        );
        assert_eq!(
            double_axes(&ir::DoubledStats::Power, &ir::Expr::Constant(2)),
            None
        );
        assert_eq!(
            double_axes(&ir::DoubledStats::Power, &ir::Expr::AnnouncedX),
            Some((true, false))
        );
    }
}
