//! The rule effects of a resolving spell or ability: a rule that is not a
//! contribution of the effect, kept on captured objects (rule 611.2).

use super::super::bindings::{Resolution, Scope};
use super::super::context::{Lowered, Lowering, NodeCapability};
use super::super::objects::{self, Objects};
use super::super::rule_change::Temporary;
use super::live::{self, Stated};
use super::{
    Effect, apply_rule, guarded, lower_duration, prohibition, source_presence,
    stable_attack_rule_subject,
};
use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::{
    ActionKind, CapturedRuleKind, DurationKind, IterationAuthority, LiveRule, Operation, Register,
    ValueType,
};

/// The action combines two independently classified combat rules on the
/// announced defending creature. It has a fixed end-of-turn duration.
pub(super) fn force_blocks(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
) -> Lowered<()> {
    use super::super::rule_change::ForcedBlockOperand;
    let mut capacity = false;
    let mut requirement = false;
    for change in effect.changes {
        let ir::Change::Rule(rule) = change else {
            return Err(lowering.refuse(
                "Change",
                change,
                NodeCapability::Engine("resolved block rules other than both forced block rules"),
            ));
        };
        match super::super::rule_change::forced_block_operand(rule) {
            Some(ForcedBlockOperand::UnlimitedCapacity) if !capacity => capacity = true,
            Some(ForcedBlockOperand::BlockEachAttacker) if !requirement => requirement = true,
            Some(ForcedBlockOperand::UnlimitedCapacity | ForcedBlockOperand::BlockEachAttacker)
            | None => {
                return Err(lowering.refuse(
                    "RuleChange",
                    rule,
                    NodeCapability::Engine(
                        "resolved block rules other than both forced block rules",
                    ),
                ));
            }
        }
    }
    if !capacity
        || !requirement
        || !scope.final_step
        || scope.resolution != Resolution::Spell
        || !matches!(effect.source, ir::ObjectRef::Source)
        || !matches!(
            effect.affected,
            ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0
            }))
        )
        || !matches!(effect.duration, ir::Duration::EndOfTurn)
        || !matches!(effect.evaluation, ir::EffectEvaluation::LiveObjects)
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("forced block operands"),
        ));
    }
    scope.emitter.target(ValueType::Target);
    if !scope
        .emitter
        .emit_sole_program(crate::compiler_combat_assignment::force_block_all_attackers_program())
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("forced block program"),
        ));
    }
    scope.bindings.combat_targets = Some(super::super::targets::CombatTargets::Resolved);
    Ok(())
}

/// Whether the rule is a contribution or restriction of the effect, which
/// one creation emits beside the other changes.
pub(super) fn joins_contributions(lowering: &mut Lowering, rule: &ir::RuleChange) -> bool {
    if super::super::rule_change::timed::prohibited_act(lowering, rule).is_some()
        || super::super::rule_change::timed::restriction(lowering, rule).is_some()
    {
        return true;
    }
    lowering
        .trial(|lowering| super::super::rule_change::temporary(lowering, rule))
        .is_some_and(|temporary| match temporary {
            Temporary::Unblockable | Temporary::UnblockableByWalls | Temporary::IgnoreDefender => {
                true
            }
            Temporary::Block
            | Temporary::BlockSource
            | Temporary::Attack
            | Temporary::RequireBlockSource
            | Temporary::CantAttack
            | Temporary::CantRegenerate
            | Temporary::CantPreventOrRedirectDamage
            | Temporary::NoCombatDamageAssignment
            | Temporary::SkipUntap
            | Temporary::SkipOwnUntap
            | Temporary::RequireBlock
            | Temporary::RequireAttackController
            | Temporary::RequireAttackOther
            | Temporary::Goad => false,
        })
}

/// "Assigns its combat damage as though it weren't blocked", with no choice.
fn assigns_as_unblocked(rule: &ir::RuleChange) -> bool {
    matches!(
        rule,
        ir::RuleChange::CombatDamage(ir::CombatDamageRule::AsUnblocked { optional: false })
    )
}

/// The rules that a contribution states for one captured object, but that a
/// described set keeps as a live rule (rule 611.2c).
fn live_contribution(rule: &ir::RuleChange) -> Option<LiveRule> {
    if matches!(
        rule,
        ir::RuleChange::CombatDamage(ir::CombatDamageRule::UseToughness)
    ) {
        Some(LiveRule::AssignsDamageByToughness)
    } else if assigns_as_unblocked(rule) {
        Some(LiveRule::AssignsDamageAsUnblocked)
    } else if matches!(
        rule,
        ir::RuleChange::Prohibit(ir::ObjectAction::BeBlocked(ir::ObjectFilter::Any))
    ) {
        Some(LiveRule::CantBeBlocked)
    } else if matches!(
        rule,
        ir::RuleChange::AttackException {
            ignore: ir::AttackCheck::Defender,
            defenders: ir::AttackDefenders::Any,
        }
    ) {
        Some(LiveRule::IgnoresDefender)
    } else {
        None
    }
}

/// The live rule of a temporary rule, for each one that the engine asks of a
/// permanent at the time of its own question.
fn stated(temporary: Temporary) -> Option<Stated> {
    match temporary {
        Temporary::Block => Some(Stated::CantBlock),
        Temporary::Attack => Some(Stated::Rule(LiveRule::AttacksIfAble)),
        Temporary::RequireAttackController => Some(Stated::Rule(LiveRule::AttacksControllerIfAble)),
        Temporary::RequireAttackOther => {
            Some(Stated::Rule(LiveRule::AttacksOtherThanControllerIfAble))
        }
        Temporary::CantAttack => Some(Stated::Rule(LiveRule::CantAttack)),
        Temporary::RequireBlock => Some(Stated::Rule(LiveRule::BlocksIfAble)),
        Temporary::SkipUntap | Temporary::SkipOwnUntap => {
            Some(Stated::Rule(LiveRule::DoesNotUntap))
        }
        Temporary::Unblockable => Some(Stated::Rule(LiveRule::CantBeBlocked)),
        Temporary::IgnoreDefender => Some(Stated::Rule(LiveRule::IgnoresDefender)),
        Temporary::UnblockableByWalls
        | Temporary::BlockSource
        | Temporary::RequireBlockSource
        | Temporary::CantRegenerate
        | Temporary::CantPreventOrRedirectDamage
        | Temporary::NoCombatDamageAssignment
        | Temporary::Goad => None,
    }
}

/// The rules of a sentence that no contribution of the effect holds, and
/// its other changes. A described set keeps each rule about it as a live rule.
pub(super) fn lone_rules<'a>(
    lowering: &mut Lowering,
    changes: &'a [ir::Change],
    described: bool,
) -> (Vec<&'a ir::RuleChange>, Vec<ir::Change>) {
    let mut alone = Vec::new();
    let mut rest = Vec::new();
    for change in changes {
        if let ir::Change::Rule(rule) = change
            && (!joins_contributions(lowering, rule)
                || described && live_contribution(rule).is_some())
        {
            alone.push(rule);
        } else {
            rest.push(change.clone());
        }
    }
    (alone, rest)
}

/// "Don't untap during that player's next untap step": the rule and its
/// duration name one player, who is not "you" (rule 502.3).
fn skips_named_untap(rule: &ir::RuleChange, duration: &ir::Duration) -> bool {
    let ir::RuleChange::UntapStep {
        players: ir::PlayerSet::One(player),
        behavior: ir::UntapBehavior::Skip,
    } = rule
    else {
        return false;
    };
    !matches!(player, ir::PlayerRef::AbilityController)
        && matches!(duration, ir::Duration::DuringNextUntapStep(named) if super::super::players::same_player(named, player))
}

/// "Can't attack you", with or without "or planeswalkers you control". The
/// engine asks the defender of each proposed attack (rule 508.1c).
fn defender_restriction(rule: &ir::RuleChange) -> Option<LiveRule> {
    if matches!(
        rule,
        ir::RuleChange::Prohibit(ir::ObjectAction::Attack(ir::AttackDefenders::Players(
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )))
    ) {
        Some(LiveRule::CantAttackController)
    } else if matches!(
        rule,
        ir::RuleChange::Prohibit(ir::ObjectAction::Attack(
            ir::AttackDefenders::PlayersAndPlaneswalkers(ir::PlayerSet::One(
                ir::PlayerRef::AbilityController
            ))
        ))
    ) {
        Some(LiveRule::CantAttackControllerOrPlaneswalkers)
    } else {
        None
    }
}

pub(super) fn rule_effect(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    rule: &ir::RuleChange,
) -> Lowered<()> {
    let change = [ir::Change::Rule(rule.clone())];
    // Neither side is fixed, so the effect keeps both descriptions (rule
    // 611.2c).
    if let ir::RuleChange::Prohibit(ir::ObjectAction::BeBlocked(blockers)) = rule
        && !matches!(blockers, ir::ObjectFilter::Any)
        && live::described(effect.affected, effect.evaluation).is_some()
    {
        return live::create_block_restriction(lowering, scope, operation, effect, blockers);
    }
    if let ir::RuleChange::Prohibit(ir::ObjectAction::Attack(ir::AttackDefenders::Objects(
        attacked,
    ))) = rule
        && live::described(effect.affected, effect.evaluation).is_some()
    {
        return live::create_described_attack_ban(lowering, scope, operation, effect, attacked);
    }
    // One permanent, and one player who can target it (rule 702.18a).
    if let ir::RuleChange::TargetableDespite {
        sources: ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(player)),
        keyword: ir::TargetingKeyword::Shroud,
    } = rule
        && matches!(
            effect.affected,
            ir::EffectSubjects::Objects(ir::ObjectSet::One(..))
        )
    {
        return live::create_ignored_shroud(lowering, scope, operation, effect, player);
    }
    if assigns_as_unblocked(rule)
        && matches!(
            effect.affected,
            ir::EffectSubjects::Objects(ir::ObjectSet::One(..))
        )
    {
        let stated = Stated::Rule(LiveRule::AssignsDamageAsUnblocked);
        return live::create(lowering, scope, operation, effect, stated);
    }
    if let Some(blockers) = prohibition::described_blockers(&change) {
        return prohibition::create_block(lowering, scope, operation, effect, blockers);
    }
    if let Some((slot, index)) = super::super::rule_change::directed_attack_target(rule) {
        return directed_attack(lowering, scope, operation, effect, slot, index);
    }
    if let Some(group) = other_player_requirement(rule, effect.affected)
        && let Some(players) = scope.bindings.player_targets
        && players.0 == group
        && players.2 == 2
    {
        let group = ir::PlayerSet::Targets(ir::TargetSlot(group));
        return live::create_other_player_requirement(lowering, scope, operation, effect, &group);
    }
    // One permanent attacks a player that the effect names (rule 508.1d).
    // The effect controller has a rule of its own.
    if let ir::RuleChange::RequireCombat {
        action: ir::ObjectAction::Attack(ir::AttackDefenders::Players(ir::PlayerSet::One(player))),
        amount: ir::RequirementAmount::AtLeast(ir::Expr::Constant(1)),
    } = rule
        && !matches!(player, ir::PlayerRef::AbilityController)
        && matches!(
            effect.affected,
            ir::EffectSubjects::Objects(ir::ObjectSet::One(..))
        )
    {
        return live::create_attack_requirement(lowering, scope, operation, effect, player);
    }
    if let ir::RuleChange::RequireCombat {
        action: ir::ObjectAction::Block(ir::ObjectFilter::SameObject(attacker)),
        amount: ir::RequirementAmount::AtLeast(ir::Expr::Constant(1)),
    } = rule
    {
        return live::create_block_requirement(lowering, scope, operation, effect, attacker);
    }
    if let ir::RuleChange::CombatCost {
        action,
        payer: ir::PlayerRef::DeclaringPlayer,
        cost,
    } = rule
    {
        return super::combat_tax::create(lowering, scope, operation, effect, (action, cost));
    }
    if let Some(rule) = defender_restriction(rule) {
        return live::create(lowering, scope, operation, effect, Stated::Rule(rule));
    }
    if skips_named_untap(rule, effect.duration) {
        return live::create_named_untap_skip(lowering, scope, operation, effect);
    }
    let described = live::described(effect.affected, effect.evaluation).is_some();
    if described && let Some(rule) = live_contribution(rule) {
        return live::create(lowering, scope, operation, effect, Stated::Rule(rule));
    }
    let temporary = lowering.field("changes", |lowering| {
        super::super::rule_change::temporary(lowering, rule)
    })?;
    // "Those creatures can't block this creature": the same rule as
    // "this creature can't be blocked by them" (rule 509.1b).
    if temporary == Temporary::BlockSource
        && let Some(creatures) = prohibition::described_group(effect.affected)
    {
        return prohibition::create_source_evasion(lowering, scope, operation, effect, creatures);
    }
    // "Your next untap step" stays with the player when the permanent changes
    // control (rule 502.3), so the effect keeps the player. A mana ability
    // names its source in its own way.
    let own_untap = temporary == Temporary::SkipOwnUntap
        && scope.mana_choice.is_none()
        && scope.source_untap != Some(super::super::bindings::SourceUntapFact::Shroud);
    // No rule of one captured object says "a player other than you", so
    // the effect of one permanent keeps it too.
    let other = temporary == Temporary::RequireAttackOther
        && matches!(
            effect.affected,
            ir::EffectSubjects::Objects(ir::ObjectSet::One(..))
        );
    if let Some(stated) = stated(temporary)
        && (described || own_untap || other)
    {
        return live::create(lowering, scope, operation, effect, stated);
    }
    create_rule_effect(lowering, scope, operation, effect, temporary)
}

pub(super) fn directed_attack(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    slot: u16,
    index: u16,
) -> Lowered<()> {
    let creature = scope.bindings.sole_target(0);
    let player = scope.bindings.sole_target(slot);
    // The requirement is one action on two announced targets, which a spell,
    // an activated ability and a triggered ability announce alike.
    let announced = match scope.resolution {
        Resolution::Spell | Resolution::Activated | Resolution::Triggered => true,
        Resolution::Other => false,
    };
    if announced
        && scope.extent == super::super::bindings::Extent::Whole
        && scope.final_step
        && matches!(effect.source, ir::ObjectRef::Source)
        && matches!(effect.duration, ir::Duration::EndOfTurn)
        && matches!(effect.evaluation, ir::EffectEvaluation::LiveObjects)
        && matches!(
            effect.affected,
            ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Target {
                slot: ir::TargetSlot(0),
                index: 0
            }))
        )
        && slot == 1
        && index == 0
        && scope.bindings.first_target_type == Some(crate::PermanentType::Creature)
        && let (Some(creature), Some(player)) = (creature, player)
        && creature.permanent
        && scope.bindings.opponent_targets.contains(&player.register)
        && scope
            .emitter
            .directed_attack(creature.register, player.register)
    {
        return Ok(());
    }
    Err(lowering.refuse(
        "Operation",
        operation,
        NodeCapability::Binding("directed attack targets"),
    ))
}

/// "Each creature they control attacks the other chosen player": the creatures
/// of the players of one target slot attack those players. The answer is the
/// slot.
fn other_player_requirement(rule: &ir::RuleChange, affected: &ir::EffectSubjects) -> Option<u16> {
    let ir::RuleChange::RequireCombat {
        action: ir::ObjectAction::Attack(ir::AttackDefenders::Players(ir::PlayerSet::Targets(at))),
        amount: ir::RequirementAmount::AtLeast(ir::Expr::Constant(1)),
    } = rule
    else {
        return None;
    };
    let ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(parts),
    }) = affected
    else {
        return None;
    };
    matches!(
        parts.as_slice(),
        [
            ir::ObjectFilter::CardType(CardType::Creature),
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::Targets(of))
        ] if of.0 == at.0
    )
    .then_some(at.0)
}

/// Rule 502.3. The next untap step belongs to the affected object's
/// controller. The existing restriction action tracks that object across
/// control changes and ends after the skipped step.
pub(super) fn skip_next_untap(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
) -> Lowered<()> {
    let ir::EffectSubjects::Objects(objects) = effect.affected else {
        return Err(lowering.refuse(
            "EffectSubjects",
            effect.affected,
            NodeCapability::Slot("untap subject"),
        ));
    };
    // Each permanent that the effect fixed keeps the rule and follows its
    // current controller (rules 608.2b and 611.2c). A described set also
    // takes later objects, which a captured rule cannot.
    if !live::fixed_set(effect.affected, effect.evaluation) {
        return Err(lowering.refuse(
            "EffectSubjects",
            effect.affected,
            NodeCapability::Engine("timed rule over a set that no predicate describes"),
        ));
    }
    if !matches!(effect.source, ir::ObjectRef::Source) {
        return Err(lowering.refuse(
            "ObjectRef",
            effect.source,
            NodeCapability::Slot("effect source"),
        ));
    }
    // The next untap step ends the rule as it passes. Another duration
    // holds it at each untap step while it lasts (rule 611.2a).
    let duration = if let ir::Duration::DuringControllersNextUntapStep = effect.duration {
        vizier_rules::CONTROLLER_UNTAP_PLACEHOLDER_DURATION
    } else if let duration @ (ir::Duration::WhileControlled { .. }
    | ir::Duration::WhileOnBattlefield(..)
    | ir::Duration::WhileMatches { .. }) = effect.duration
    {
        lowering.field("duration", |lowering| {
            lower_duration(lowering, duration, Some(scope.resolution))
        })?
    } else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("untap restriction for this duration"),
        ));
    };
    let affected = lowering.field("affected", |lowering| {
        objects::lower_objects(lowering, scope, objects)
    })?;
    // The resolution frame supplies the identity that owns the effect.
    scope.ability();
    // "For as long as this remains on the battlefield" never starts once
    // the source has left (rule 611.2b).
    let present = source_presence(lowering, scope, effect.duration, &duration)?;
    guarded(scope, present, |scope| match affected {
        Objects::One(object) => {
            let target = objects::as_target(scope, object);
            restrict_untap(scope, target, duration);
        }
        Objects::Set(collection, maximum) => {
            let item = scope.emitter.register(ValueType::Object);
            scope.emitter.open_block();
            let target = objects::as_target(scope, item);
            restrict_untap(scope, target, duration);
            let operations = scope.emitter.close_block();
            scope.emitter.push(Operation::ForEach {
                collection,
                item,
                maximum,
                authority: IterationAuthority::FiniteCollection,
                operations,
            });
        }
    });
    Ok(())
}

/// A mana ability's activation supplies its own source as the affected
/// object. "Your next untap step" remains tied to the activating player
/// when that object changes controller (rules 109.5 and 605.3b).
fn skip_mana_source_untap(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
) -> Lowered<()> {
    if scope.source_untap == Some(super::super::bindings::SourceUntapFact::Shroud)
        && scope.resolution == Resolution::Activated
        && !scope.final_step
        && matches!(effect.source, ir::ObjectRef::Source)
        && matches!(
            effect.affected,
            ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        )
        && matches!(effect.evaluation, ir::EffectEvaluation::LiveObjects)
        && matches!(
            effect.duration,
            ir::Duration::DuringNextUntapStep(ir::PlayerRef::AbilityController)
        )
    {
        scope.source_untap = Some(super::super::bindings::SourceUntapFact::Skip);
        return Ok(());
    }
    if scope.resolution != super::super::bindings::Resolution::Activated
        || scope.mana_choice.is_none()
        || !matches!(effect.source, ir::ObjectRef::Source)
        || !matches!(
            effect.affected,
            ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        )
        || !matches!(effect.evaluation, ir::EffectEvaluation::LiveObjects)
        || !matches!(
            effect.duration,
            ir::Duration::DuringNextUntapStep(ir::PlayerRef::AbilityController)
        )
    {
        // `plan_object_untap_restriction` follows the controller of the
        // object; only a mana activation names its own controller.
        let capability = if matches!(
            effect.affected,
            ir::EffectSubjects::Objects(ir::ObjectSet::One(..))
        ) {
            NodeCapability::Engine("untap restriction for one player's next untap step")
        } else {
            NodeCapability::Engine("timed rule over a live set of objects")
        };
        return Err(lowering.refuse("Operation", operation, capability));
    }
    let source = scope.emitter.parameter(ValueType::Target);
    restrict_untap(
        scope,
        source,
        vizier_rules::CONTROLLER_UNTAP_PLACEHOLDER_DURATION,
    );
    Ok(())
}

fn restrict_untap(scope: &mut Scope, target: Register, value: DurationKind) {
    let duration = scope.emitter.register(ValueType::Duration);
    scope.emitter.push(Operation::ConstDuration {
        out: duration,
        value,
    });
    super::super::operation::apply(
        scope,
        ActionKind::RestrictObjectUntap,
        vec![target, duration],
        1,
    );
}

/// "Can't block this turn": a rule effect on one object that lasts the
/// duration (rule 611.2a), created as the spell resolves.
pub(super) fn create_rule_effect(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    temporary: Temporary,
) -> Lowered<()> {
    // "Blocks this creature" names a second object, so it is the live rule
    // of one attacker and not a rule on one captured object.
    if temporary == Temporary::RequireBlockSource {
        return live::create_block_requirement(
            lowering,
            scope,
            operation,
            effect,
            &ir::ObjectRef::Source,
        );
    }
    if matches!(
        temporary,
        Temporary::Attack
            | Temporary::RequireBlock
            | Temporary::RequireAttackController
            | Temporary::CantAttack
            | Temporary::CantRegenerate
            | Temporary::CantPreventOrRedirectDamage
            | Temporary::NoCombatDamageAssignment
            | Temporary::Goad
    ) && !stable_attack_rule_subject(effect.affected, effect.evaluation)
        && !live::fixed_set(effect.affected, effect.evaluation)
    {
        // A described set also takes later objects (rule 611.2c), and a
        // rule effect captures one.
        let capability =
            NodeCapability::Engine("timed rule over a set that no predicate describes");
        return Err(lowering.field("affected", |lowering| {
            lowering.refuse("EffectSubjects", effect.affected, capability)
        }));
    }
    let rule = match temporary {
        // The attacked player makes the second one a directed requirement
        // below.
        Temporary::Attack | Temporary::RequireAttackController => CapturedRuleKind::AttackIfAble,
        Temporary::Block => CapturedRuleKind::CantBlock,
        Temporary::CantAttack => CapturedRuleKind::CantAttack,
        Temporary::CantRegenerate => CapturedRuleKind::CantRegenerate,
        Temporary::CantPreventOrRedirectDamage => {
            CapturedRuleKind::CantPreventOrRedirectDamageToObject
        }
        Temporary::NoCombatDamageAssignment => CapturedRuleKind::AssignsNoCombatDamage,
        Temporary::BlockSource => CapturedRuleKind::CantBlockSource,
        Temporary::RequireBlock => CapturedRuleKind::BlockIfAble,
        Temporary::Goad => CapturedRuleKind::LastingGoad,
        Temporary::SkipUntap => return skip_next_untap(lowering, scope, operation, effect),
        Temporary::SkipOwnUntap => {
            return skip_mana_source_untap(lowering, scope, operation, effect);
        }
        Temporary::Unblockable
        | Temporary::UnblockableByWalls
        | Temporary::IgnoreDefender
        | Temporary::RequireAttackOther
        | Temporary::RequireBlockSource => {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("this rule on one captured object"),
            ));
        }
    };
    if !matches!(effect.source, ir::ObjectRef::Source) {
        return Err(lowering.field("source", |lowering| {
            lowering.refuse(
                "ObjectRef",
                effect.source,
                NodeCapability::Slot("effect source"),
            )
        }));
    }
    if temporary == Temporary::CantAttack
        && let ir::Duration::DuringNextTurn(player) = effect.duration
        && let ir::EffectSubjects::Objects(ir::ObjectSet::One(subject)) = effect.affected
        && super::super::event_pair::schedule_attack_restriction(scope, subject, player)
    {
        return Ok(());
    }
    // A directed requirement ends with the turn; its action takes no
    // duration. A rule effect keeps any duration that the engine holds
    // (rule 611.2a).
    if temporary == Temporary::RequireAttackController
        && !matches!(effect.duration, ir::Duration::EndOfTurn)
    {
        return Err(lowering.refuse(
            "Duration",
            effect.duration,
            NodeCapability::Engine("directed attack requirement for this duration"),
        ));
    }
    // Combat-pair resolutions receive the observed object before the ability.
    let pair_affected =
        if let ir::EffectSubjects::Objects(set @ ir::ObjectSet::One(ir::ObjectRef::BlockPair(_))) =
            effect.affected
        {
            Some(lowering.field("affected", |lowering| {
                lowering.field("Objects", |lowering| {
                    objects::lower_objects(lowering, scope, set)
                })
            }))
        } else {
            None
        };
    let ability = scope.ability();
    let _ = ability;
    let duration = lowering.field("duration", |lowering| {
        lower_duration(lowering, effect.duration, Some(scope.resolution))
    });
    let affected = pair_affected.unwrap_or_else(|| {
        lowering.field("affected", |lowering| match effect.affected {
            ir::EffectSubjects::Objects(set) => lowering.field("Objects", |lowering| {
                objects::lower_objects(lowering, scope, set)
            }),
            ir::EffectSubjects::Players(..) => Err(lowering.refuse(
                "EffectSubjects",
                effect.affected,
                NodeCapability::Slot("affected players"),
            )),
        })
    });
    let (duration, affected) = (duration?, affected?);
    match affected {
        Objects::One(object) => {
            let target = objects::as_target(scope, object);
            keep_rule(scope, temporary, rule, target, duration);
        }
        // Each member that the effect fixed keeps the rule.
        Objects::Set(collection, maximum)
            if live::fixed_set(effect.affected, effect.evaluation) =>
        {
            let item = scope.emitter.register(ValueType::Object);
            scope.emitter.open_block();
            let target = objects::as_target(scope, item);
            keep_rule(scope, temporary, rule, target, duration);
            let operations = scope.emitter.close_block();
            scope.emitter.push(Operation::ForEach {
                collection,
                item,
                maximum,
                authority: IterationAuthority::FiniteCollection,
                operations,
            });
        }
        Objects::Set(..) => {
            return Err(lowering.refuse(
                "Operation",
                operation,
                NodeCapability::Engine("timed rule over a set that no predicate describes"),
            ));
        }
    }
    Ok(())
}

/// Keep the rule on one captured object. A requirement to attack the
/// controller of the effect captures that player.
fn keep_rule(
    scope: &mut Scope,
    temporary: Temporary,
    rule: CapturedRuleKind,
    target: Register,
    duration: DurationKind,
) {
    if temporary == Temporary::RequireAttackController {
        let controller = scope.controller();
        let player = objects::as_target(scope, controller);
        super::super::operation::apply(
            scope,
            ActionKind::RequireAttackAtPlayer,
            vec![target, player],
            1,
        );
    } else {
        apply_rule(scope, rule, target, duration);
    }
}

pub(super) fn grant_damage_history(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    rule: CapturedRuleKind,
) -> Lowered<()> {
    if !matches!(effect.source, ir::ObjectRef::Source)
        || !matches!(
            effect.affected,
            ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::Source))
        )
        || !matches!(effect.evaluation, ir::EffectEvaluation::Snapshot)
        || !matches!(effect.duration, ir::Duration::EndOfTurn)
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("damage history grant operands"),
        ));
    }
    let duration = lowering.field("duration", |lowering| {
        lower_duration(lowering, effect.duration, None)
    })?;
    let subject = objects::lower_object(lowering, scope, &ir::ObjectRef::Source)?;
    scope.ability();
    apply_rule(scope, rule, subject, duration);
    Ok(())
}

/// A static rule about damage by its bearer reads the engine's turn
/// history, including damage dealt before the rule was granted.
pub(super) fn granted_damage_history_rule(ability: &ir::Ability) -> Option<CapturedRuleKind> {
    let ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Objects(objects),
        changes,
    } = ability
    else {
        return None;
    };
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(filters),
    } = objects
    else {
        return None;
    };
    if matches!(
        super::super::event_subject::damage_history(filters),
        Some(ir::ObjectRef::Source)
    ) && matches!(
        changes.as_slice(),
        [ir::Change::Rule(ir::RuleChange::Prohibit(
            ir::ObjectAction::Regenerate
        ))]
    ) {
        Some(CapturedRuleKind::CantRegenerateDamagedBySource)
    } else {
        None
    }
}
