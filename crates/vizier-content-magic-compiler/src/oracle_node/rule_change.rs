//! Owner of `ir::RuleChange` for static abilities: rules about how an
//! object untaps, attacks, blocks and is blocked, and the blocking filters
//! they carry.
//!
//! A static rule is a restriction the engine reads while its source is on
//! the battlefield (rule 611.3). Each rule is one `EmitRestriction`
//! operation whose kind and operands the catalog's decoder reads back; the
//! catalog spec names the same rule for the affected object.
//!
//! - Rule 502.3: the active player untaps their permanents in the untap
//!   step, unless an effect says a permanent doesn't or may choose not to.
//! - Rules 508.1c and 508.1d: an attack restriction forbids a declaration
//!   and an attack requirement obliges one, as far as the restrictions
//!   allow.
//! - Rules 509.1b and 509.1c: a block restriction forbids a declaration and
//!   a block requirement obliges one, as far as the restrictions allow.
//!
//! A rule the catalog holds for one affected object and not for another is
//! refused for the other.

use crate::gather::Gather as _;
use oracle_ir_grammar::model::{ir, mtg_types::CardType, mtg_types::SubType};
use vizier_rules::{CombatCostUnit, Operation, Program, ProgramKind, RestrictionKind, ValueType};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::emit::Emitter;
use super::static_ability::{NodeStatic, selected_contribution};
use super::{filter, keyword, vocabulary};
use crate::{
    BasicLandType, BlockPowerRestriction, BlockProhibition, BlockerRestrictionSpec,
    CombatParticipationRole, EffectSpec, GrantedKeyword, ManaColor, PermanentType,
    StaticPermanentEffect, StaticPermanentSelector, StaticRuleEffect, UntapRestrictionSubject,
};

mod activation_allowance;
mod attack_ban;
mod attack_charge;
mod cast_ban;
mod evasion;
mod keyword_cast_cost;
pub(super) mod player_combat;
pub(super) mod prohibition;
mod spell_abilities;
pub(super) mod targeting;
pub(super) use spell_abilities::lower_set as spell_set_abilities;
pub(super) use spell_abilities::{cast_by_controller, split_origin};
mod gap;
pub(super) mod offered_cost;
mod ordinal_cost;
mod player_gap;
mod player_keeps;
mod player_protection;
mod resolved;
mod spell_cost;
pub(super) use spell_cost::rule_inputs;
mod spell_timing;
mod spend_any;
pub(super) mod timed;
pub(super) use offered_cost::with_parts as offered_with_parts;
pub(super) use ordinal_cost::ordinal_spell_cost;
pub(super) use resolved::resolved;
pub(super) use spell_cost::controlled_subtype_discount;
pub(in crate::oracle_node) use spell_cost::{Units, reduction_units};
pub(super) use spell_cost::{
    caster, counted_spell_cost, counted_stack_adjustment, guarded_spell_cost, spell_cost,
};

const TYPE: &str = "RuleChange";

/// A rule about combat or the untap step, apart from the object it
/// affects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Rule {
    /// Landwalk does not prevent a block (rule 702.14).
    LandwalkDoesNotApply,
    /// "Doesn't untap during its controller's untap step" (rule 502.3).
    DoesNotUntap,
    /// "You may choose not to untap this permanent" (rule 502.3).
    MayChooseNotToUntap,
    /// "Attacks each combat if able" (rule 508.1d).
    AttacksEachCombat,
    /// "Blocks each combat if able" (rule 509.1c).
    BlocksEachCombat,
    /// "Is goaded", by the controller of the source (rule 701.15).
    Goaded,
    CantAttackController,
    /// "Can't attack you or planeswalkers you control" (rule 508.1c).
    CantAttackControllerOrPlaneswalkers,
    AttacksAttachedController,
    MustBeBlockedByAllFlying,
    /// "All creatures able to block it do so" (rule 509.1c).
    MustBeBlockedByAllAble,
    /// "Must be blocked if able" (rule 509.1c).
    MustBeBlockedIfAble,
    /// "Can't be blocked" (rule 509.1b).
    CantBeBlocked,
    CantBeBlockedByWalls,
    /// "Can't be blocked except by Walls."
    BlockableOnlyByWalls,
    BlockableOnlyByWallsOrFlying,
    BlockableOnlyByArtifactOrColor(ManaColor),
    CantBeBlockedByKeyword(GrantedKeyword),
    CantBeBlockedByArtifactCreatures,
    CantBeBlockedByColor(ManaColor),
    CantBeBlockedByPowerAtLeast(i64),
    CantBeBlockedByPowerAtMost(i64),
    CantBeBlockedByMoreThanOne,
    /// The first half of "can't be blocked except by three or more
    /// creatures": the blockers must be creatures.
    BlockersMustBeCreatures,
    /// The second half: at least three blockers.
    AtLeastThreeBlockers,
    BlockedOnlyByAll,
    /// "Can't block" (rule 509.1b).
    CantBlock,
    /// A blocker is prohibited from blocking the source.
    CantBlockSource,
    CantBlockPowerAtLeast(i64),
    CantBlockColorPowerAtLeast(ManaColor, i64),
    CanBlockOnlyFlying,
    /// Assign combat damage using toughness instead of power (rule 510.1a).
    CombatDamageUsingToughness,
    /// Assignment permission leaves the creature blocked (510.1c).
    MayAssignAsUnblocked,
    /// A source may block this many additional creatures (rule 509.1b).
    AdditionalBlockCapacity(u16),
    /// One additional blocker slot for each Equipment attached to the source.
    BlockCapacityPerEquipment,
    TapPowerBonus {
        crew: u16,
        saddle: u16,
    },
    UnlimitedBlockCapacity,
    /// "Can't attack" (rule 508.1c).
    CantAttack,
    CantAttackUnlessDefenderControls(BasicLandType),
    /// "Can't attack its owner", of the object with the ability.
    CantAttackOwner,
    /// "Can't attack its owner or planeswalkers its owner controls".
    CantAttackOwnerOrPlaneswalkers,
    /// "Can't attack a player it has already attacked this turn".
    CantAttackPlayerItAttacked,
    CantAttackUntappedDefender(i64),
    CantAttackUnlessControllerPays(u32),
    CantAttackControllerUnlessPaid {
        cost: u32,
        player: bool,
        planeswalkers: bool,
    },
    CantBlockUnlessControllerPays(u32),
    /// "Can't block creatures you control unless their controller pays ...".
    CantBlockControllersCreaturesUnlessPaid {
        amount: u32,
        unit: CombatCostUnit,
    },
    CantBlockPowerUnlessPaid(i64, u32),
    AttacksAlone,
    IgnoreSummoningSickness,
    CantActivateAbilities,
    TargetingBySpell,
    TargetingByColor(crate::StaticTargetingOrigin, crate::ManaColor),
    /// Players other than the effect controller cannot acquire the object.
    CantGainControlByOthers,
    TargetingByAbilityOf(PermanentType),
    AuraAttachment {
        exempt_source: bool,
        preserve_existing: bool,
    },
    /// "Can't attack alone" and its kin: at least `u16` other creatures
    /// must take the same part in combat.
    Participation(CombatParticipationRole, u16),
    /// "This spell can't be countered" (rule 101.2).
    Uncounterable,
    /// "This spell can't be copied" (rule 101.2).
    Uncopiable,
    /// An act that the affected object can't take part in, or whose
    /// abilities can't be activated (rule 101.2).
    Prohibit(vizier_rules::ProhibitedAct),
    /// "Can attack as though it didn't have defender" (rules 609.4 and
    /// 702.3b). The engine reads it from a contribution.
    AttackDespiteDefender,
}

/// A rule a spell or ability creates for the rest of a turn (rule 611.2a).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Temporary {
    /// An object may attack despite Defender (rule 702.3b).
    IgnoreDefender,
    /// An affected object attacks each combat if able (rule 508.1d).
    Attack,
    /// "Can't block this turn" (rule 509.1b).
    Block,
    /// "Can't block this creature this turn", the source of the ability.
    BlockSource,
    /// Target blocks this ability source if able.
    RequireBlockSource,
    /// An affected object cannot attack.
    CantAttack,
    /// An affected object cannot regenerate.
    CantRegenerate,
    /// Damage to the affected object cannot be prevented or redirected.
    CantPreventOrRedirectDamage,
    /// The affected object assigns no combat damage (rule 510.1).
    NoCombatDamageAssignment,
    /// Walls cannot block the affected object.
    UnblockableByWalls,
    /// "Can't be blocked this turn" (rule 509.1b).
    Unblockable,
    /// An object skips an untap step of its controller (rule 502.3).
    SkipUntap,
    /// The player who activated the ability skips untapping its source.
    SkipOwnUntap,
    /// "Blocks this turn if able" (rule 509.1c).
    RequireBlock,
    /// "Attacks you this turn if able" (rule 508.1d).
    RequireAttackController,
    /// "Attacks a player other than you if able" (rule 508.1d).
    RequireAttackOther,
    /// Goaded by the effect's controller for its duration.
    Goad,
}

/// Lower a rule change an effect creates with a duration.
pub(super) fn temporary(lowering: &mut Lowering, rule: &ir::RuleChange) -> Lowered<Temporary> {
    let temporary = if matches!(
        rule,
        ir::RuleChange::AttackException {
            ignore: ir::AttackCheck::Defender,
            defenders: ir::AttackDefenders::Any,
        }
    ) {
        Some(Temporary::IgnoreDefender)
    } else if matches!(
        rule,
        ir::RuleChange::RequireCombat {
            action: ir::ObjectAction::Attack(ir::AttackDefenders::Any),
            amount: ir::RequirementAmount::AtLeast(ir::Expr::Constant(1)),
        }
    ) {
        Some(Temporary::Attack)
    } else if matches!(
        rule,
        ir::RuleChange::RequireCombat {
            action: ir::ObjectAction::Block(ir::ObjectFilter::SameObject(ir::ObjectRef::Source)),
            amount: ir::RequirementAmount::AtLeast(ir::Expr::Constant(1)),
        }
    ) {
        Some(Temporary::RequireBlockSource)
    } else if matches!(
        rule,
        ir::RuleChange::RequireCombat {
            action: ir::ObjectAction::Block(ir::ObjectFilter::Any),
            amount: ir::RequirementAmount::AtLeast(ir::Expr::Constant(1)),
        }
    ) {
        Some(Temporary::RequireBlock)
    } else if matches!(
        rule,
        ir::RuleChange::RequireCombat {
            action: ir::ObjectAction::Attack(ir::AttackDefenders::Players(ir::PlayerSet::One(
                ir::PlayerRef::AbilityController
            ))),
            amount: ir::RequirementAmount::AtLeast(ir::Expr::Constant(1)),
        }
    ) {
        Some(Temporary::RequireAttackController)
    } else if matches!(
        rule,
        ir::RuleChange::RequireCombat {
            action: ir::ObjectAction::Attack(ir::AttackDefenders::Players(
                ir::PlayerSet::OthersThan(ir::PlayerRef::AbilityController)
            )),
            amount: ir::RequirementAmount::AtLeast(ir::Expr::Constant(1)),
        }
    ) {
        Some(Temporary::RequireAttackOther)
    } else if matches!(
        rule,
        ir::RuleChange::UntapStep {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            behavior: ir::UntapBehavior::Skip,
        }
    ) {
        Some(Temporary::SkipOwnUntap)
    } else if matches!(rule, ir::RuleChange::UntapStep { .. }) {
        matches!(lower(lowering, rule)?, Rule::DoesNotUntap).then_some(Temporary::SkipUntap)
    } else if matches!(
        rule,
        ir::RuleChange::CombatDamage(ir::CombatDamageRule::NoAssignment)
    ) {
        Some(Temporary::NoCombatDamageAssignment)
    } else if matches!(
        rule,
        ir::RuleChange::Unique(ir::UniqueObjectRule::DamageToItUnpreventable)
    ) {
        Some(Temporary::CantPreventOrRedirectDamage)
    } else if matches!(
        rule,
        ir::RuleChange::GoadedBy(ir::PlayerRef::AbilityController)
    ) {
        Some(Temporary::Goad)
    } else if let ir::RuleChange::Prohibit(action) = rule {
        if matches!(action, ir::ObjectAction::Regenerate) {
            Some(Temporary::CantRegenerate)
        } else if matches!(action, ir::ObjectAction::Attack(ir::AttackDefenders::Any)) {
            Some(Temporary::CantAttack)
        } else if matches!(
            action,
            ir::ObjectAction::BeBlocked(ir::ObjectFilter::Subtype(SubType::Wall))
        ) {
            Some(Temporary::UnblockableByWalls)
        } else if let ir::ObjectAction::Block(attackers) = action {
            if matches!(attackers, ir::ObjectFilter::Any) {
                Some(Temporary::Block)
            } else if matches!(
                attackers,
                ir::ObjectFilter::SameObject(ir::ObjectRef::Source)
            ) {
                Some(Temporary::BlockSource)
            } else {
                None
            }
        } else if let ir::ObjectAction::BeBlocked(blockers) = action
            && matches!(blockers, ir::ObjectFilter::Any)
        {
            Some(Temporary::Unblockable)
        } else {
            None
        }
    } else {
        None
    };
    temporary.ok_or_else(|| lowering.refuse(TYPE, rule, gap::timed(rule)))
}

/// Whether this rule counts exactly the Equipment attached to its source.
/// Scope and composition are checked by the static ability owner.
pub(super) fn block_capacity_per_equipment(rule: &ir::RuleChange) -> bool {
    let ir::RuleChange::BlockCapacity(ir::BlockCapacity::Additional(ir::Expr::CountObjects(
        objects,
    ))) = rule
    else {
        return false;
    };
    let ir::ObjectSet::Zone {
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::AllOf(filters),
    } = objects.as_ref()
    else {
        return false;
    };
    filters.len() == 2
        && filters
            .iter()
            .any(|filter| matches!(filter, ir::ObjectFilter::Subtype(SubType::Equipment)))
        && filters.iter().any(|filter| {
            matches!(filter, ir::ObjectFilter::AttachedTo(host)
                if matches!(host.as_ref(), ir::ObjectFilter::SameObject(ir::ObjectRef::Source)))
        })
}

/// Operands accepted by the deployed all-attacker blocking action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ForcedBlockOperand {
    UnlimitedCapacity,
    BlockEachAttacker,
}

pub(super) fn forced_block_operand(rule: &ir::RuleChange) -> Option<ForcedBlockOperand> {
    if matches!(
        rule,
        ir::RuleChange::BlockCapacity(ir::BlockCapacity::Unlimited)
    ) {
        Some(ForcedBlockOperand::UnlimitedCapacity)
    } else if matches!(
        rule,
        ir::RuleChange::RequireCombat {
            action: ir::ObjectAction::Block(ir::ObjectFilter::Any),
            amount: ir::RequirementAmount::Each,
        }
    ) {
        Some(ForcedBlockOperand::BlockEachAttacker)
    } else {
        None
    }
}

/// The directed requirement names a separately announced player target.
pub(super) fn directed_attack_target(rule: &ir::RuleChange) -> Option<(u16, u16)> {
    if let ir::RuleChange::RequireCombat {
        action:
            ir::ObjectAction::Attack(ir::AttackDefenders::Players(ir::PlayerSet::One(
                ir::PlayerRef::Target { slot, index },
            ))),
        amount: ir::RequirementAmount::AtLeast(ir::Expr::Constant(1)),
    } = rule
    {
        Some((slot.0, *index))
    } else {
        None
    }
}

/// Lower one rule change.
pub(super) fn lower(lowering: &mut Lowering, rule: &ir::RuleChange) -> Lowered<Rule> {
    // A fixed amount that the engine's operand does not hold.
    let refuse = |lowering: &mut Lowering, part: &'static str| {
        lowering.refuse(TYPE, rule, NodeCapability::Engine(part))
    };
    match rule {
        ir::RuleChange::BlockedAsThoughLacking(operand)
            if matches!(operand.as_ref(), ir::Operand::Term { family, form, operands }
                if family == "CheckHasable" && form == "AnyLandwalk" && operands.is_empty()) =>
        {
            Ok(Rule::LandwalkDoesNotApply)
        }
        ir::RuleChange::CantGainControl(ir::PlayerSet::OthersThan(
            ir::PlayerRef::AbilityController,
        )) => Ok(Rule::CantGainControlByOthers),
        ir::RuleChange::CantAttackDefenderIf(condition) => defender_power(condition)
            .map(Rule::CantAttackUntappedDefender)
            // The defender restrictions read a basic land type or an
            // untapped creature's power.
            .ok_or_else(|| {
                lowering.refuse(
                    TYPE,
                    rule,
                    NodeCapability::Engine("attack restriction by this fact of a defender"),
                )
            }),
        ir::RuleChange::UntapStep { players, behavior } => {
            let controller = matches!(
                players,
                ir::PlayerSet::One(ir::PlayerRef::ControllerOf(object))
                    if matches!(object.as_ref(), ir::ObjectRef::Affected)
            );
            if !controller {
                // `untap_step_plan` untaps the permanents of the active
                // player only.
                return Err(lowering.refuse(
                    TYPE,
                    rule,
                    NodeCapability::Engine("untap during another player's untap step"),
                ));
            }
            match behavior {
                ir::UntapBehavior::Skip => Ok(Rule::DoesNotUntap),
                ir::UntapBehavior::Optional => Ok(Rule::MayChooseNotToUntap),
                ir::UntapBehavior::Additional => Err(lowering.refuse(
                    TYPE,
                    rule,
                    NodeCapability::Engine("second untap of one permanent in a step"),
                )),
            }
        }
        ir::RuleChange::RequireCombat { action, amount } => require(lowering, rule, action, amount),
        ir::RuleChange::GoadedBy(ir::PlayerRef::AbilityController) => Ok(Rule::Goaded),
        ir::RuleChange::Prohibit(action) => prohibit(lowering, rule, action),
        ir::RuleChange::CombatGroup {
            role,
            participants,
            others_only,
            comparison,
            amount: ir::Expr::Constant(amount),
        } => combat_group(
            lowering,
            rule,
            role,
            participants,
            *others_only,
            comparison,
            *amount,
        ),
        ir::RuleChange::CombatCost {
            action:
                action @ (ir::ObjectAction::Attack(ir::AttackDefenders::Any)
                | ir::ObjectAction::Block(ir::ObjectFilter::Any)),
            payer: ir::PlayerRef::DeclaringPlayer,
            cost,
        } => {
            // Declaring the attacker or blocker costs {N} (rules 508.1h, 509.1g).
            let generic = match cost.parts.as_slice() {
                [ir::CostPart::Mana(mana)] => match mana.as_slice() {
                    [ir::ManaSymbol::Generic(amount)] if *amount > 0 => Some(*amount),
                    _ => None,
                },
                _ => None,
            };
            generic
                .map(|cost| {
                    if matches!(action, ir::ObjectAction::Block(_)) {
                        Rule::CantBlockUnlessControllerPays(cost)
                    } else {
                        Rule::CantAttackUnlessControllerPays(cost)
                    }
                })
                .ok_or_else(|| lowering.refuse(TYPE, rule, gap::cost(action, &cost.parts)))
        }
        ir::RuleChange::CombatCost {
            action: action @ ir::ObjectAction::Attack(defenders),
            payer: ir::PlayerRef::DeclaringPlayer,
            cost,
        } if attack_charge::charged_defenders(defenders).is_some() => {
            attack_charge::lower(lowering, rule, action, defenders, cost)
        }
        ir::RuleChange::CombatCost {
            action: action @ ir::ObjectAction::Block(ir::ObjectFilter::AllOf(filters)),
            payer: ir::PlayerRef::DeclaringPlayer,
            cost,
        } => {
            if creature_and(filters).is_some_and(controlled_by_you) {
                return attack_charge::lower_block(lowering, rule, action, cost);
            }
            let minimum = creature_and(filters).and_then(power_bound);
            let [ir::CostPart::Mana(mana)] = cost.parts.as_slice() else {
                return Err(lowering.refuse(TYPE, rule, gap::cost(action, &cost.parts)));
            };
            if let (Some(PowerBound::AtLeast(power)), [ir::ManaSymbol::Generic(amount)]) =
                (minimum, mana.as_slice())
                && *amount > 0
            {
                Ok(Rule::CantBlockPowerUnlessPaid(power, *amount))
            } else {
                Err(lowering.refuse(TYPE, rule, gap::cost(action, &cost.parts)))
            }
        }
        ir::RuleChange::AttackException {
            ignore: ir::AttackCheck::SummoningSickness,
            defenders: ir::AttackDefenders::Any,
        } => Ok(Rule::IgnoreSummoningSickness),
        ir::RuleChange::AttackException {
            ignore: ir::AttackCheck::Defender,
            defenders: ir::AttackDefenders::Any,
        } => Ok(Rule::AttackDespiteDefender),
        ir::RuleChange::CombatDamage(ir::CombatDamageRule::AsUnblocked { optional: true }) => {
            Ok(Rule::MayAssignAsUnblocked)
        }
        ir::RuleChange::CombatDamage(ir::CombatDamageRule::UseToughness) => {
            Ok(Rule::CombatDamageUsingToughness)
        }
        ir::RuleChange::BlockCapacity(ir::BlockCapacity::Unlimited) => {
            Ok(Rule::UnlimitedBlockCapacity)
        }
        ir::RuleChange::BlockCapacity(ir::BlockCapacity::Additional(ir::Expr::Constant(value))) => {
            let additional = u16::try_from(*value)
                .ok()
                .filter(|value| *value > 0)
                .ok_or_else(|| refuse(lowering, "block capacity out of range"))?;
            Ok(Rule::AdditionalBlockCapacity(additional))
        }
        ir::RuleChange::TapPowerBonus {
            cost,
            bonus: ir::Expr::Constant(n),
        } => {
            let power = u16::try_from(*n)
                .ok()
                .filter(|p| *p > 0)
                .ok_or_else(|| refuse(lowering, "tap power bonus out of range"))?;
            match cost {
                ir::TapPowerCost::Crew => Ok(Rule::TapPowerBonus {
                    crew: power,
                    saddle: 0,
                }),
                ir::TapPowerCost::Saddle => Ok(Rule::TapPowerBonus {
                    crew: 0,
                    saddle: power,
                }),
                // `TapPowerBonus` states a crew and a saddle amount only.
                ir::TapPowerCost::Station => {
                    Err(lowering.refuse(TYPE, rule, NodeCapability::Engine("station power bonus")))
                }
            }
        }
        // The object that receives the rule is left out of the check.
        // "Can't have or gain flying" (rule 613.1f).
        ir::RuleChange::CantGainAbility(ability) => lowering.field("CantGainAbility", |lowering| {
            let keyword = keyword::removed_family(lowering, ability)?;
            let tag = u8::try_from(keyword.runtime_tag()).map_err(|_| {
                lowering.refuse(
                    "RuleChange",
                    rule,
                    NodeCapability::Engine("prohibition on gaining this keyword"),
                )
            })?;
            Ok(Rule::Prohibit(vizier_rules::ProhibitedAct::HaveKeyword(
                tag,
            )))
        }),
        ir::RuleChange::TapCostUsesToughness(ir::TapPowerCost::Crew) => Ok(Rule::Prohibit(
            vizier_rules::ProhibitedAct::PaysWithToughness(vizier_rules::ToughnessPayment::Crew),
        )),
        ir::RuleChange::TapCostUsesToughness(ir::TapPowerCost::Saddle) => Ok(Rule::Prohibit(
            vizier_rules::ProhibitedAct::PaysWithToughness(vizier_rules::ToughnessPayment::Saddle),
        )),
        // Exerting does nothing of its own, so a plain permission is enough.
        ir::RuleChange::MayExert(None) => Ok(Rule::Prohibit(vizier_rules::ProhibitedAct::MayExert)),
        // The permission of the controller of the source alone.
        ir::RuleChange::TargetableDespite {
            sources:
                ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
            keyword: ir::TargetingKeyword::Hexproof,
        } => Ok(Rule::Prohibit(vizier_rules::ProhibitedAct::IgnoredHexproof)),
        ir::RuleChange::Unique(ir::UniqueObjectRule::BlockedOnlyByAll) => {
            Ok(Rule::BlockedOnlyByAll)
        }
        ir::RuleChange::LegendRuleExempt => {
            Ok(Rule::Prohibit(vizier_rules::ProhibitedAct::LegendRule))
        }
        ir::RuleChange::DamageStaysMarked => {
            Ok(Rule::Prohibit(vizier_rules::ProhibitedAct::DamageRemoval))
        }
        ir::RuleChange::BlockedAsThoughLacking(ability) => lowering
            .field("BlockedAsThoughLacking", |lowering| {
                evasion::of_attacker(lowering, ability).map(Rule::Prohibit)
            }),
        ir::RuleChange::BlocksDespite {
            attackers,
            evasion: ability,
        } => lowering.field("BlocksDespite", |lowering| {
            evasion::of_blocker(lowering, attackers, ability).map(Rule::Prohibit)
        }),
        ir::RuleChange::Primitive { .. }
        | ir::RuleChange::CombatGroup { .. }
        | ir::RuleChange::CombatCost { .. }
        | ir::RuleChange::AttackException { .. }
        | ir::RuleChange::BlockWhileTapped
        | ir::RuleChange::BlockCapacity(ir::BlockCapacity::Additional(..))
        | ir::RuleChange::CombatDamage(..)
        | ir::RuleChange::GoadedBy(..)
        | ir::RuleChange::TapPowerBonus { .. }
        | ir::RuleChange::MayExert(..)
        | ir::RuleChange::TargetableDespite { .. }
        | ir::RuleChange::AttachOnlyTo(..)
        | ir::RuleChange::BlocksOnlyIf(..)
        | ir::RuleChange::BlockedByDefender { .. }
        | ir::RuleChange::AttackDrags(..)
        | ir::RuleChange::AttacksWhenAttacking(..)
        | ir::RuleChange::TapCostUsesToughness(..)
        | ir::RuleChange::CounterLimit { .. }
        | ir::RuleChange::ActivationsEachTurn { .. }
        | ir::RuleChange::OwnActivationCost { .. }
        | ir::RuleChange::AssignDamageTo { .. }
        | ir::RuleChange::Unique(..)
        | ir::RuleChange::TapPowerMultiplier { .. }
        | ir::RuleChange::CantGainControl(..) => {
            Err(lowering.refuse(TYPE, rule, gap::missing(rule)))
        }
    }
}

/// A requirement the affected object attacks or is blocked under.
fn require(
    lowering: &mut Lowering,
    rule: &ir::RuleChange,
    action: &ir::ObjectAction,
    amount: &ir::RequirementAmount,
) -> Lowered<Rule> {
    let refuse = |lowering: &mut Lowering| lowering.refuse(TYPE, rule, gap::requirement(action));
    let at_least_one = matches!(
        amount,
        ir::RequirementAmount::AtLeast(ir::Expr::Constant(1))
    );
    let each = matches!(amount, ir::RequirementAmount::Each);
    match action {
        ir::ObjectAction::Attack(ir::AttackDefenders::Any) if at_least_one => {
            Ok(Rule::AttacksEachCombat)
        }
        ir::ObjectAction::Attack(ir::AttackDefenders::Players(players))
            if at_least_one && super::players::attached_controller(players) =>
        {
            Ok(Rule::AttacksAttachedController)
        }
        ir::ObjectAction::BeBlocked(filter) if each && super::filter::flying_creatures(filter) => {
            Ok(Rule::MustBeBlockedByAllFlying)
        }
        ir::ObjectAction::BeBlocked(ir::ObjectFilter::Any) if at_least_one => {
            Ok(Rule::MustBeBlockedIfAble)
        }
        ir::ObjectAction::BeBlocked(ir::ObjectFilter::Any)
            if matches!(
                amount,
                ir::RequirementAmount::AtLeast(ir::Expr::Constant(2))
            ) =>
        {
            Ok(Rule::Prohibit(
                vizier_rules::ProhibitedAct::RequireTwoBlockers,
            ))
        }
        ir::ObjectAction::BeBlocked(ir::ObjectFilter::CardType(CardType::Creature)) if each => {
            Ok(Rule::MustBeBlockedByAllAble)
        }
        ir::ObjectAction::Block(ir::ObjectFilter::Any) if at_least_one => {
            Ok(Rule::BlocksEachCombat)
        }
        ir::ObjectAction::Counter
        | ir::ObjectAction::Copy
        | ir::ObjectAction::Attack(..)
        | ir::ObjectAction::Block(..)
        | ir::ObjectAction::BeBlocked(..)
        | ir::ObjectAction::Activate(..)
        | ir::ObjectAction::Untap
        | ir::ObjectAction::Regenerate
        | ir::ObjectAction::Sacrifice
        | ir::ObjectAction::BeTargeted(..)
        | ir::ObjectAction::ReceiveCounters(..)
        | ir::ObjectAction::Transform
        | ir::ObjectAction::PhaseOut
        | ir::ObjectAction::Crew
        | ir::ObjectAction::Cast
        | ir::ObjectAction::BeAttachedBy { .. }
        | ir::ObjectAction::TurnFaceUp
        | ir::ObjectAction::BecomeSuspected
        | ir::ObjectAction::BeBeamedUp
        | ir::ObjectAction::ChangeControl
        | ir::ObjectAction::LoseCounters(..)
        | ir::ObjectAction::BeAttacked
        | ir::ObjectAction::PhaseIn
        | ir::ObjectAction::BePlayed => Err(refuse(lowering)),
    }
}

/// A prohibition on the affected object.
fn prohibit(
    lowering: &mut Lowering,
    rule: &ir::RuleChange,
    action: &ir::ObjectAction,
) -> Lowered<Rule> {
    match action {
        ir::ObjectAction::BeBlocked(blockers) => {
            lowering.field("BeBlocked", |lowering| blockers_of(lowering, blockers))
        }
        ir::ObjectAction::Block(attackers) => {
            lowering.field("Block", |lowering| blocked_attackers(lowering, attackers))
        }
        ir::ObjectAction::Attack(ir::AttackDefenders::Any) => Ok(Rule::CantAttack),
        ir::ObjectAction::Attack(ir::AttackDefenders::Players(ir::PlayerSet::One(
            ir::PlayerRef::AbilityController,
        ))) => Ok(Rule::CantAttackController),
        ir::ObjectAction::Attack(ir::AttackDefenders::PlayersAndPlaneswalkers(
            ir::PlayerSet::One(ir::PlayerRef::AbilityController),
        )) => Ok(Rule::CantAttackControllerOrPlaneswalkers),
        ir::ObjectAction::Attack(defenders) => lowering.field("Attack", |lowering| {
            match attack_ban::of_source(defenders) {
                Some(rule) => Ok(rule),
                None => defender_controls_basic_land(lowering, defenders),
            }
        }),
        ir::ObjectAction::Activate(ir::ActivationFilter::Any) => Ok(Rule::CantActivateAbilities),
        ir::ObjectAction::Counter => Ok(Rule::Uncounterable),
        ir::ObjectAction::Copy => Ok(Rule::Uncopiable),
        // "Can't crew Vehicles".
        ir::ObjectAction::Crew => Ok(Rule::Prohibit(vizier_rules::ProhibitedAct::Crew)),
        ir::ObjectAction::Transform => Ok(Rule::Prohibit(vizier_rules::ProhibitedAct::Change(
            vizier_rules::ObjectChange::Transform,
        ))),
        ir::ObjectAction::TurnFaceUp => Ok(Rule::Prohibit(vizier_rules::ProhibitedAct::Change(
            vizier_rules::ObjectChange::TurnFaceUp,
        ))),
        ir::ObjectAction::Activate(abilities) => {
            match prohibition::activation_class(abilities) {
                // The affected objects name the source.
                Some((class, None)) => Ok(Rule::Prohibit(vizier_rules::ProhibitedAct::Activate(
                    class, None,
                ))),
                Some((_, Some(_))) | None => {
                    // `ProhibitedAct::Activate` names fixed classes of
                    // ability.
                    Err(lowering.refuse(
                        TYPE,
                        rule,
                        NodeCapability::Engine("activation prohibition by this class of ability"),
                    ))
                }
            }
        }
        ir::ObjectAction::BeTargeted(filter) => {
            lowering.field("BeTargeted", |lowering| targeting(lowering, filter))
        }
        // "This creature can't be equipped."
        ir::ObjectAction::BeAttachedBy {
            attachments: ir::ObjectFilter::Subtype(SubType::Equipment),
            keep_existing: false,
        } => Ok(change(vizier_rules::ObjectChange::BecomeEquipped)),
        ir::ObjectAction::BeAttachedBy {
            attachments,
            keep_existing,
        } => lowering.field("BeAttachedBy", |lowering| {
            aura_attachment(lowering, attachments, *keep_existing)
        }),
        ir::ObjectAction::Sacrifice => Ok(change(vizier_rules::ObjectChange::Sacrifice)),
        ir::ObjectAction::Untap => Ok(change(vizier_rules::ObjectChange::BecomeUntapped)),
        ir::ObjectAction::BecomeSuspected => {
            Ok(change(vizier_rules::ObjectChange::BecomeSuspected))
        }
        ir::ObjectAction::ReceiveCounters(kind) => {
            let kind = match kind {
                Some(kind) => Some(vocabulary::counter_kind(lowering, kind)?),
                None => None,
            };
            Ok(Rule::Prohibit(
                vizier_rules::ProhibitedAct::ReceiveCounters(kind),
            ))
        }
        ir::ObjectAction::LoseCounters(kind) => {
            let kind = vocabulary::counter_kind(lowering, kind)?;
            Ok(Rule::Prohibit(vizier_rules::ProhibitedAct::KeepsCounters(
                kind,
            )))
        }
        ir::ObjectAction::Regenerate
        | ir::ObjectAction::PhaseOut
        | ir::ObjectAction::Cast
        | ir::ObjectAction::BeBeamedUp
        | ir::ObjectAction::ChangeControl
        | ir::ObjectAction::BeAttacked
        | ir::ObjectAction::PhaseIn
        | ir::ObjectAction::BePlayed => Err(lowering.refuse(TYPE, rule, gap::prohibition(action))),
    }
}

/// A change of the affected permanent that the rule keeps from happening.
fn change(change: vizier_rules::ObjectChange) -> Rule {
    Rule::Prohibit(vizier_rules::ProhibitedAct::Change(change))
}

/// The stack object and, for abilities, the source of that ability are
/// distinct operands (rules 112.1 and 115.1).
fn targeting(lowering: &mut Lowering, filter: &ir::ObjectFilter) -> Lowered<Rule> {
    use ir::ObjectFilter as F;
    if matches!(filter, F::OnStack(ir::StackTrait::Spell)) {
        return Ok(Rule::TargetingBySpell);
    }
    if let F::AllOf(terms) = filter {
        let pair = match terms.as_slice() {
            [F::OnStack(ir::StackTrait::Spell), F::Color(color)]
            | [F::Color(color), F::OnStack(ir::StackTrait::Spell)] => {
                Some((crate::StaticTargetingOrigin::Spell, color))
            }
            [F::Not(nonspell), F::AbilityOf(source)] | [F::AbilityOf(source), F::Not(nonspell)]
                if matches!(nonspell.as_ref(), F::OnStack(ir::StackTrait::Spell)) =>
            {
                if let F::Color(color) = source.as_ref() {
                    Some((crate::StaticTargetingOrigin::Ability, color))
                } else {
                    None
                }
            }
            _ => None,
        };
        if let Some((origin, color)) = pair
            && let Some(color) = vocabulary::fixed_color(color)
        {
            return Ok(Rule::TargetingByColor(origin, color));
        }
    }
    if let F::AllOf(terms) = filter {
        let pair = match terms.as_slice() {
            [F::AbilityOf(source), F::Not(excluded)] | [F::Not(excluded), F::AbilityOf(source)] => {
                Some((source, excluded))
            }
            _ => None,
        };
        if let Some((source, excluded)) = pair
            && matches!(excluded.as_ref(), F::OnStack(ir::StackTrait::Spell))
            && let F::CardType(kind) = source.as_ref()
            && let Some(kind) = vocabulary::permanent_type(kind)
        {
            return Ok(Rule::TargetingByAbilityOf(kind));
        }
    }
    // The engine reads what a spell is, not what its targets could be.
    let gap = if matches!(filter, F::CanTargetOnly(..)) {
        "targeting restriction by what a spell or ability can target"
    } else {
        "targeting restriction by this kind of origin"
    };
    Err(lowering.refuse("ObjectFilter", filter, NodeCapability::Engine(gap)))
}

/// Rule 303.4: the source exemption and existing-attachment policy are
/// independent. No other attachment kind is implied by an Aura filter.
fn aura_attachment(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
    preserve_existing: bool,
) -> Lowered<Rule> {
    use ir::ObjectFilter as F;
    let exempt_source = if matches!(filter, F::Subtype(SubType::Aura)) {
        Some(false)
    } else if let F::AllOf(terms) = filter {
        match terms.as_slice() {
            [F::Subtype(SubType::Aura), F::Not(exempt)]
            | [F::Not(exempt), F::Subtype(SubType::Aura)]
                if matches!(exempt.as_ref(), F::SameObject(ir::ObjectRef::Source)) =>
            {
                Some(true)
            }
            _ => None,
        }
    } else {
        None
    };
    exempt_source
        .map(|exempt_source| Rule::AuraAttachment {
            exempt_source,
            preserve_existing,
        })
        .ok_or_else(|| {
            lowering.refuse(
                "ObjectFilter",
                filter,
                // `can_attach_equipment` reads protection and card types.
                NodeCapability::Engine("prohibition on being attached by these permanents"),
            )
        })
}

/// The creatures a filter of blockers selects, as a type and one more
/// test. The export spells "creatures with ..." as a creature type beside
/// the test, in either order.
fn creature_and(filters: &[ir::ObjectFilter]) -> Option<&ir::ObjectFilter> {
    match filters {
        [ir::ObjectFilter::CardType(CardType::Creature), other]
        | [other, ir::ObjectFilter::CardType(CardType::Creature)] => Some(other),
        _ => None,
    }
}

fn controlled_by_you(filter: &ir::ObjectFilter) -> bool {
    matches!(
        filter,
        ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController))
    )
}

/// A bound on a creature's power.
#[derive(Clone, Copy)]
enum PowerBound {
    AtLeast(i64),
    AtMost(i64),
}

/// A defending player's permanents, evaluated for this attack.
fn defender_controls(condition: &ir::Condition) -> Option<&ir::ObjectFilter> {
    let ir::Condition::Compare {
        left: ir::Expr::CountObjects(objects),
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
    } = condition
    else {
        return None;
    };
    let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                zone: ir::EventZone::Battlefield,
                players: ir::PlayerSet::One(ir::PlayerRef::DefendingPlayerOf(source)),
            },
        kind: ir::ObjectKind::Permanent,
        filter,
    } = objects.as_ref()
    else {
        return None;
    };
    matches!(source.as_ref(), ir::ObjectRef::Source).then_some(filter)
}

fn defender_power(condition: &ir::Condition) -> Option<i64> {
    let ir::ObjectFilter::AllOf(terms) = defender_controls(condition)? else {
        return None;
    };
    if terms.len()!=3
        || !terms.iter().any(|term|matches!(term,ir::ObjectFilter::CardType(CardType::Creature)))
        || !terms.iter().any(|term|matches!(term,ir::ObjectFilter::Not(inner) if matches!(inner.as_ref(),ir::ObjectFilter::Tapped)))
    {return None;}
    let PowerBound::AtLeast(n) = terms.iter().find_map(power_bound)? else {
        return None;
    };
    Some(n)
}

/// Evaluate the snow-land test for the actual defending player at the
/// declaration of blockers. The power threshold applies to the blocker.
pub(super) fn snow_land_blocking(
    condition: &ir::Condition,
    then: &[ir::Ability],
) -> Option<super::NodeStatic> {
    use ir::{ObjectFilter as Filter, ObjectRef::Source};
    if !super::scoped::snow_land(defender_controls(condition)?) {
        return None;
    }
    let [
        ir::Ability::Static {
            kind: ir::StaticKind::Ordinary,
            affected: ir::EffectSubjects::Objects(ir::ObjectSet::One(Source)),
            changes,
        },
    ] = then
    else {
        return None;
    };
    let [
        ir::Change::Rule(ir::RuleChange::Prohibit(ir::ObjectAction::BeBlocked(Filter::AllOf(
            blockers,
        )))),
    ] = changes.as_slice()
    else {
        return None;
    };
    let ([Filter::CardType(CardType::Creature), power]
    | [power, Filter::CardType(CardType::Creature)]) = blockers.as_slice()
    else {
        return None;
    };
    let PowerBound::AtLeast(minimum) = power_bound(power)? else {
        return None;
    };
    let program = crate::compiler_effects::constant_restriction_program(
        vec![minimum],
        RestrictionKind::CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand,
    );
    Some(super::static_ability::source_contribution(
        program,
        vec![],
        false,
    ))
}

/// "Power N or greater" and "power N or less" over a constant.
fn power_bound(filter: &ir::ObjectFilter) -> Option<PowerBound> {
    let ir::ObjectFilter::Property {
        property: ir::Property::Power,
        test:
            ir::NumberTest::Compare {
                comparison,
                value: ir::Expr::Constant(power),
            },
    } = filter
    else {
        return None;
    };
    match comparison {
        ir::Comparison::GreaterOrEqual => Some(PowerBound::AtLeast(*power)),
        ir::Comparison::LessOrEqual => Some(PowerBound::AtMost(*power)),
        ir::Comparison::Equal
        | ir::Comparison::NotEqual
        | ir::Comparison::Less
        | ir::Comparison::Greater
        | ir::Comparison::SameParity
        | ir::Comparison::DifferentParity => None,
    }
}

/// "Creatures with flying."
fn flying_creatures(filter: &ir::ObjectFilter) -> bool {
    matches!(
        filter,
        ir::ObjectFilter::AllOf(filters)
            if matches!(creature_and(filters), Some(ir::ObjectFilter::HasKeyword(ir::Keyword::Flying)))
    )
}

/// The only blockers an object can be blocked by (rule 509.1b): no
/// creature outside `allowed` can block it.
fn blockable_only_by(
    lowering: &mut Lowering,
    blockers: &ir::ObjectFilter,
    allowed: &ir::ObjectFilter,
) -> Lowered<Rule> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "ObjectFilter",
            blockers,
            NodeCapability::Engine("block restriction by this description of blockers"),
        )
    };
    match allowed {
        ir::ObjectFilter::Subtype(SubType::Wall) => Ok(Rule::BlockableOnlyByWalls),
        ir::ObjectFilter::CardType(CardType::Creature) => Ok(Rule::BlockersMustBeCreatures),
        ir::ObjectFilter::AnyOf(filters) if filters.len() == 2 => {
            fn color_creature(filter: &ir::ObjectFilter) -> Option<&ir::ObjectFilter> {
                if let ir::ObjectFilter::AllOf(parts) = filter {
                    creature_and(parts)
                } else {
                    None
                }
            }
            let artifact_creature = |filter: &ir::ObjectFilter| {
                matches!(filter, ir::ObjectFilter::AllOf(parts) if matches!(parts.as_slice(),
                    [ir::ObjectFilter::CardType(CardType::Artifact), ir::ObjectFilter::CardType(CardType::Creature)]
                    | [ir::ObjectFilter::CardType(CardType::Creature), ir::ObjectFilter::CardType(CardType::Artifact)]))
            };
            let color = if artifact_creature(&filters[0]) {
                color_creature(&filters[1])
            } else if artifact_creature(&filters[1]) {
                color_creature(&filters[0])
            } else {
                None
            };
            if let Some(ir::ObjectFilter::Color(color)) = color {
                if let Some(color) = vocabulary::color(lowering, color)? {
                    return Ok(Rule::BlockableOnlyByArtifactOrColor(color));
                }
                return Err(refuse(lowering));
            }
            match filters.as_slice() {
                [ir::ObjectFilter::Subtype(SubType::Wall), flying]
                | [flying, ir::ObjectFilter::Subtype(SubType::Wall)]
                    if flying_creatures(flying) =>
                {
                    Ok(Rule::BlockableOnlyByWallsOrFlying)
                }
                _ => Err(refuse(lowering)),
            }
        }
        ir::ObjectFilter::AnyOf(filters) => match filters.as_slice() {
            [ir::ObjectFilter::Subtype(SubType::Wall), flying]
            | [flying, ir::ObjectFilter::Subtype(SubType::Wall)]
                if flying_creatures(flying) =>
            {
                Ok(Rule::BlockableOnlyByWallsOrFlying)
            }
            _ => Err(refuse(lowering)),
        },
        ir::ObjectFilter::AllOf(..)
        | ir::ObjectFilter::Not(..)
        | ir::ObjectFilter::CardType(..)
        | ir::ObjectFilter::Subtype(..)
        | ir::ObjectFilter::Supertype(..)
        | ir::ObjectFilter::Color(..)
        | ir::ObjectFilter::Colorless
        | ir::ObjectFilter::HasKeyword(..)
        | ir::ObjectFilter::ControlledBy(..)
        | ir::ObjectFilter::OwnedBy(..)
        | ir::ObjectFilter::Token
        | ir::ObjectFilter::Tapped
        | ir::ObjectFilter::Attacking
        | ir::ObjectFilter::Blocking
        | ir::ObjectFilter::Any
        | ir::ObjectFilter::ExiledWith(..)
        | ir::ObjectFilter::Primitive { .. }
        | ir::ObjectFilter::Condition(..)
        | ir::ObjectFilter::Cast { .. }
        | ir::ObjectFilter::EnteredFrom(..)
        | ir::ObjectFilter::HasKeywordFamily(..)
        | ir::ObjectFilter::TargetsAny(..)
        | ir::ObjectFilter::OnStack(..)
        | ir::ObjectFilter::AbilityOf(..)
        | ir::ObjectFilter::HasActivatedAbility(..)
        | ir::ObjectFilter::InSet(..)
        | ir::ObjectFilter::Name(..)
        | ir::ObjectFilter::InZone(..)
        | ir::ObjectFilter::BlockedByObject(..)
        | ir::ObjectFilter::AttackingDefender(..)
        | ir::ObjectFilter::Chosen(..)
        | ir::ObjectFilter::IsCard
        | ir::ObjectFilter::SameObject(..)
        | ir::ObjectFilter::SharesNameWith(..)
        | ir::ObjectFilter::Property { .. }
        | ir::ObjectFilter::Counters { .. }
        | ir::ObjectFilter::Modified
        | ir::ObjectFilter::DamagedBy(..)
        | ir::ObjectFilter::Shares { .. }
        | ir::ObjectFilter::SharesNameWithAny(..)
        | ir::ObjectFilter::SharesNameWithAnother(..)
        | ir::ObjectFilter::DealtExcessBy(..)
        | ir::ObjectFilter::ArrivedThisTurn { .. }
        | ir::ObjectFilter::MadeBy(..)
        | ir::ObjectFilter::SharesWithAny { .. }
        | ir::ObjectFilter::SharesWithEach { .. }
        | ir::ObjectFilter::WasAttachedTo(..)
        | ir::ObjectFilter::State(..)
        | ir::ObjectFilter::AttachedTo(..)
        | ir::ObjectFilter::BlockingObject(..)
        | ir::ObjectFilter::NthCast { .. }
        | ir::ObjectFilter::KickedWith(..)
        | ir::ObjectFilter::HasAttached(..)
        | ir::ObjectFilter::AttachedToPlayer(..)
        | ir::ObjectFilter::Extreme { .. }
        | ir::ObjectFilter::ManaSpentFrom(..)
        | ir::ObjectFilter::SharesColorWith(..)
        | ir::ObjectFilter::ChosenFilter
        | ir::ObjectFilter::SharesColorWithAny(..)
        | ir::ObjectFilter::History { .. }
        | ir::ObjectFilter::ManaSpent { .. }
        | ir::ObjectFilter::AlternateCostPaid(..)
        | ir::ObjectFilter::ManaCostIs(..)
        | ir::ObjectFilter::ManaSymbolInCost(..)
        | ir::ObjectFilter::BlockingAny(..)
        | ir::ObjectFilter::BlockedByAny(..)
        | ir::ObjectFilter::PairedWith(..)
        | ir::ObjectFilter::BandedWith(..)
        | ir::ObjectFilter::AttachedCount { .. }
        | ir::ObjectFilter::ProtectedBy(..)
        | ir::ObjectFilter::NameFirstPrintedIn(..)
        | ir::ObjectFilter::InStartingDeck(..)
        | ir::ObjectFilter::CanTargetOnly(..)
        | ir::ObjectFilter::WouldDestroy(..)
        | ir::ObjectFilter::TargetableBy(..)
        | ir::ObjectFilter::CouldEnchant(..)
        | ir::ObjectFilter::CouldProduce(..)
        | ir::ObjectFilter::CouldProduceManaOf(..)
        | ir::ObjectFilter::ExiledBy { .. }
        | ir::ObjectFilter::Noted(..)
        | ir::ObjectFilter::ChosenBy { .. }
        | ir::ObjectFilter::ChosenOn { .. }
        | ir::ObjectFilter::DraftNoted(..)
        | ir::ObjectFilter::InPile(..)
        | ir::ObjectFilter::InSector(..)
        | ir::ObjectFilter::NthChosen(..)
        | ir::ObjectFilter::AttackingSame(..)
        | ir::ObjectFilter::CastFromAmong(..)
        | ir::ObjectFilter::SharesTypeFrom { .. }
        | ir::ObjectFilter::SameCard(..)
        | ir::ObjectFilter::SharesMostCommonColor(..)
        | ir::ObjectFilter::TargetCount(..)
        | ir::ObjectFilter::MostCommonCreatureTypeIn(..)
        | ir::ObjectFilter::SharesColorWithMana(..)
        | ir::ObjectFilter::ManaCostPayableWith(..)
        | ir::ObjectFilter::TargetedBy(..)
        | ir::ObjectFilter::ColorOutsideCommanderIdentity(..)
        | ir::ObjectFilter::CouldBeEnchantedBy(..)
        | ir::ObjectFilter::CreatedWith(..)
        | ir::ObjectFilter::AssimilatedWith(..)
        | ir::ObjectFilter::CommanderOf(..)
        | ir::ObjectFilter::NameMatches(..)
        | ir::ObjectFilter::RepresentsCharacter(..)
        | ir::ObjectFilter::PrintingHas(..)
        | ir::ObjectFilter::CastPaymentParticipant { .. }
        | ir::ObjectFilter::HasUnsharedCreatureTypeFrom { .. }
        | ir::ObjectFilter::RepresentsAnimal(..)
        | ir::ObjectFilter::RepresentsCharacterTrait(..)
        | ir::ObjectFilter::NameFromChoice(..)
        | ir::ObjectFilter::IllustratedByChoice(..)
        | ir::ObjectFilter::SharesPlaneAffiliationColor { .. }
        | ir::ObjectFilter::HasReminderText
        | ir::ObjectFilter::MatchesAnyCreatureType { .. }
        | ir::ObjectFilter::ControlledContinuouslySince { .. }
        | ir::ObjectFilter::HasDefinedCharacteristics
        | ir::ObjectFilter::HasBasicLandType => Err(refuse(lowering)),
    }
}

/// The blockers an object can't be blocked by (rule 509.1b).
fn blockers_of(lowering: &mut Lowering, blockers: &ir::ObjectFilter) -> Lowered<Rule> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "ObjectFilter",
            blockers,
            NodeCapability::Engine("block restriction by this description of blockers"),
        )
    };
    match blockers {
        ir::ObjectFilter::Any => Ok(Rule::CantBeBlocked),
        ir::ObjectFilter::Subtype(SubType::Wall) => Ok(Rule::CantBeBlockedByWalls),
        ir::ObjectFilter::Not(allowed) => blockable_only_by(lowering, blockers, allowed),
        ir::ObjectFilter::AllOf(filters) => {
            if let [
                ir::ObjectFilter::CardType(CardType::Artifact),
                ir::ObjectFilter::CardType(CardType::Creature),
            ]
            | [
                ir::ObjectFilter::CardType(CardType::Creature),
                ir::ObjectFilter::CardType(CardType::Artifact),
            ] = filters.as_slice()
            {
                return Ok(Rule::CantBeBlockedByArtifactCreatures);
            }
            let Some(test) = creature_and(filters) else {
                return Err(refuse(lowering));
            };
            if matches!(test, ir::ObjectFilter::Not(inner) if matches!(inner.as_ref(), ir::ObjectFilter::Subtype(SubType::Wall)))
            {
                return Ok(Rule::BlockableOnlyByWalls);
            }
            if let ir::ObjectFilter::HasKeyword(keyword) = test {
                return lowering
                    .field("HasKeyword", |lowering| keyword::granted(lowering, keyword))
                    .map(Rule::CantBeBlockedByKeyword);
            }
            if let ir::ObjectFilter::Color(color) = test {
                return match lowering
                    .field("Color", |lowering| vocabulary::color(lowering, color))?
                {
                    Some(color) => Ok(Rule::CantBeBlockedByColor(color)),
                    None => Err(refuse(lowering)),
                };
            }
            match power_bound(test) {
                Some(PowerBound::AtLeast(power)) => Ok(Rule::CantBeBlockedByPowerAtLeast(power)),
                Some(PowerBound::AtMost(power)) => Ok(Rule::CantBeBlockedByPowerAtMost(power)),
                None => Err(refuse(lowering)),
            }
        }
        ir::ObjectFilter::AnyOf(..)
        | ir::ObjectFilter::CardType(..)
        | ir::ObjectFilter::Subtype(..)
        | ir::ObjectFilter::Supertype(..)
        | ir::ObjectFilter::Color(..)
        | ir::ObjectFilter::Colorless
        | ir::ObjectFilter::HasKeyword(..)
        | ir::ObjectFilter::ControlledBy(..)
        | ir::ObjectFilter::OwnedBy(..)
        | ir::ObjectFilter::Token
        | ir::ObjectFilter::Tapped
        | ir::ObjectFilter::Attacking
        | ir::ObjectFilter::Blocking
        | ir::ObjectFilter::ExiledWith(..)
        | ir::ObjectFilter::Primitive { .. }
        | ir::ObjectFilter::Condition(..)
        | ir::ObjectFilter::Cast { .. }
        | ir::ObjectFilter::EnteredFrom(..)
        | ir::ObjectFilter::HasKeywordFamily(..)
        | ir::ObjectFilter::TargetsAny(..)
        | ir::ObjectFilter::OnStack(..)
        | ir::ObjectFilter::AbilityOf(..)
        | ir::ObjectFilter::HasActivatedAbility(..)
        | ir::ObjectFilter::InSet(..)
        | ir::ObjectFilter::Name(..)
        | ir::ObjectFilter::InZone(..)
        | ir::ObjectFilter::BlockedByObject(..)
        | ir::ObjectFilter::AttackingDefender(..)
        | ir::ObjectFilter::Chosen(..)
        | ir::ObjectFilter::IsCard
        | ir::ObjectFilter::SameObject(..)
        | ir::ObjectFilter::SharesNameWith(..)
        | ir::ObjectFilter::Property { .. }
        | ir::ObjectFilter::Counters { .. }
        | ir::ObjectFilter::Modified
        | ir::ObjectFilter::DamagedBy(..)
        | ir::ObjectFilter::Shares { .. }
        | ir::ObjectFilter::SharesNameWithAny(..)
        | ir::ObjectFilter::SharesNameWithAnother(..)
        | ir::ObjectFilter::DealtExcessBy(..)
        | ir::ObjectFilter::ArrivedThisTurn { .. }
        | ir::ObjectFilter::MadeBy(..)
        | ir::ObjectFilter::SharesWithAny { .. }
        | ir::ObjectFilter::SharesWithEach { .. }
        | ir::ObjectFilter::WasAttachedTo(..)
        | ir::ObjectFilter::State(..)
        | ir::ObjectFilter::AttachedTo(..)
        | ir::ObjectFilter::BlockingObject(..)
        | ir::ObjectFilter::NthCast { .. }
        | ir::ObjectFilter::KickedWith(..)
        | ir::ObjectFilter::HasAttached(..)
        | ir::ObjectFilter::AttachedToPlayer(..)
        | ir::ObjectFilter::Extreme { .. }
        | ir::ObjectFilter::ManaSpentFrom(..)
        | ir::ObjectFilter::SharesColorWith(..)
        | ir::ObjectFilter::ChosenFilter
        | ir::ObjectFilter::SharesColorWithAny(..)
        | ir::ObjectFilter::History { .. }
        | ir::ObjectFilter::ManaSpent { .. }
        | ir::ObjectFilter::AlternateCostPaid(..)
        | ir::ObjectFilter::ManaCostIs(..)
        | ir::ObjectFilter::ManaSymbolInCost(..)
        | ir::ObjectFilter::BlockingAny(..)
        | ir::ObjectFilter::BlockedByAny(..)
        | ir::ObjectFilter::PairedWith(..)
        | ir::ObjectFilter::BandedWith(..)
        | ir::ObjectFilter::AttachedCount { .. }
        | ir::ObjectFilter::ProtectedBy(..)
        | ir::ObjectFilter::NameFirstPrintedIn(..)
        | ir::ObjectFilter::InStartingDeck(..)
        | ir::ObjectFilter::CanTargetOnly(..)
        | ir::ObjectFilter::WouldDestroy(..)
        | ir::ObjectFilter::TargetableBy(..)
        | ir::ObjectFilter::CouldEnchant(..)
        | ir::ObjectFilter::CouldProduce(..)
        | ir::ObjectFilter::CouldProduceManaOf(..)
        | ir::ObjectFilter::ExiledBy { .. }
        | ir::ObjectFilter::Noted(..)
        | ir::ObjectFilter::ChosenBy { .. }
        | ir::ObjectFilter::ChosenOn { .. }
        | ir::ObjectFilter::DraftNoted(..)
        | ir::ObjectFilter::InPile(..)
        | ir::ObjectFilter::InSector(..)
        | ir::ObjectFilter::NthChosen(..)
        | ir::ObjectFilter::AttackingSame(..)
        | ir::ObjectFilter::CastFromAmong(..)
        | ir::ObjectFilter::SharesTypeFrom { .. }
        | ir::ObjectFilter::SameCard(..)
        | ir::ObjectFilter::SharesMostCommonColor(..)
        | ir::ObjectFilter::TargetCount(..)
        | ir::ObjectFilter::MostCommonCreatureTypeIn(..)
        | ir::ObjectFilter::SharesColorWithMana(..)
        | ir::ObjectFilter::ManaCostPayableWith(..)
        | ir::ObjectFilter::TargetedBy(..)
        | ir::ObjectFilter::ColorOutsideCommanderIdentity(..)
        | ir::ObjectFilter::CouldBeEnchantedBy(..)
        | ir::ObjectFilter::CreatedWith(..)
        | ir::ObjectFilter::AssimilatedWith(..)
        | ir::ObjectFilter::CommanderOf(..)
        | ir::ObjectFilter::NameMatches(..)
        | ir::ObjectFilter::RepresentsCharacter(..)
        | ir::ObjectFilter::PrintingHas(..)
        | ir::ObjectFilter::CastPaymentParticipant { .. }
        | ir::ObjectFilter::HasUnsharedCreatureTypeFrom { .. }
        | ir::ObjectFilter::RepresentsAnimal(..)
        | ir::ObjectFilter::RepresentsCharacterTrait(..)
        | ir::ObjectFilter::NameFromChoice(..)
        | ir::ObjectFilter::IllustratedByChoice(..)
        | ir::ObjectFilter::SharesPlaneAffiliationColor { .. }
        | ir::ObjectFilter::HasReminderText
        | ir::ObjectFilter::MatchesAnyCreatureType { .. }
        | ir::ObjectFilter::ControlledContinuouslySince { .. }
        | ir::ObjectFilter::HasDefinedCharacteristics
        | ir::ObjectFilter::HasBasicLandType => Err(refuse(lowering)),
    }
}

/// The attackers a creature can't block (rule 509.1b), or can block only.
fn blocked_attackers(lowering: &mut Lowering, attackers: &ir::ObjectFilter) -> Lowered<Rule> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "ObjectFilter",
            attackers,
            NodeCapability::Engine("block restriction that tests each attacker with a predicate"),
        )
    };
    match attackers {
        ir::ObjectFilter::Any => Ok(Rule::CantBlock),
        ir::ObjectFilter::SameObject(ir::ObjectRef::Source) => Ok(Rule::CantBlockSource),
        // "Can block only creatures with flying."
        ir::ObjectFilter::Not(allowed) if flying_creatures(allowed) => Ok(Rule::CanBlockOnlyFlying),
        ir::ObjectFilter::AllOf(filters) => {
            if let Some(test) = creature_and(filters)
                && let Some(PowerBound::AtLeast(power)) = power_bound(test)
            {
                return Ok(Rule::CantBlockPowerAtLeast(power));
            }
            if let [
                ir::ObjectFilter::CardType(CardType::Creature),
                ir::ObjectFilter::Color(color),
                power,
            ] = filters.as_slice()
                && let Some(PowerBound::AtLeast(minimum)) = power_bound(power)
            {
                return match lowering
                    .field("Color", |lowering| vocabulary::color(lowering, color))?
                {
                    Some(color) => Ok(Rule::CantBlockColorPowerAtLeast(color, minimum)),
                    None => Err(refuse(lowering)),
                };
            }
            Err(refuse(lowering))
        }
        ir::ObjectFilter::AnyOf(..)
        | ir::ObjectFilter::Not(..)
        | ir::ObjectFilter::CardType(..)
        | ir::ObjectFilter::Subtype(..)
        | ir::ObjectFilter::Supertype(..)
        | ir::ObjectFilter::Color(..)
        | ir::ObjectFilter::Colorless
        | ir::ObjectFilter::HasKeyword(..)
        | ir::ObjectFilter::ControlledBy(..)
        | ir::ObjectFilter::OwnedBy(..)
        | ir::ObjectFilter::Token
        | ir::ObjectFilter::Tapped
        | ir::ObjectFilter::Attacking
        | ir::ObjectFilter::Blocking
        | ir::ObjectFilter::ExiledWith(..)
        | ir::ObjectFilter::Primitive { .. }
        | ir::ObjectFilter::Condition(..)
        | ir::ObjectFilter::Cast { .. }
        | ir::ObjectFilter::EnteredFrom(..)
        | ir::ObjectFilter::HasKeywordFamily(..)
        | ir::ObjectFilter::TargetsAny(..)
        | ir::ObjectFilter::OnStack(..)
        | ir::ObjectFilter::AbilityOf(..)
        | ir::ObjectFilter::HasActivatedAbility(..)
        | ir::ObjectFilter::InSet(..)
        | ir::ObjectFilter::Name(..)
        | ir::ObjectFilter::InZone(..)
        | ir::ObjectFilter::BlockedByObject(..)
        | ir::ObjectFilter::AttackingDefender(..)
        | ir::ObjectFilter::Chosen(..)
        | ir::ObjectFilter::IsCard
        | ir::ObjectFilter::SameObject(..)
        | ir::ObjectFilter::SharesNameWith(..)
        | ir::ObjectFilter::Property { .. }
        | ir::ObjectFilter::Counters { .. }
        | ir::ObjectFilter::Modified
        | ir::ObjectFilter::DamagedBy(..)
        | ir::ObjectFilter::Shares { .. }
        | ir::ObjectFilter::SharesNameWithAny(..)
        | ir::ObjectFilter::SharesNameWithAnother(..)
        | ir::ObjectFilter::DealtExcessBy(..)
        | ir::ObjectFilter::ArrivedThisTurn { .. }
        | ir::ObjectFilter::MadeBy(..)
        | ir::ObjectFilter::SharesWithAny { .. }
        | ir::ObjectFilter::SharesWithEach { .. }
        | ir::ObjectFilter::WasAttachedTo(..)
        | ir::ObjectFilter::State(..)
        | ir::ObjectFilter::AttachedTo(..)
        | ir::ObjectFilter::BlockingObject(..)
        | ir::ObjectFilter::NthCast { .. }
        | ir::ObjectFilter::KickedWith(..)
        | ir::ObjectFilter::HasAttached(..)
        | ir::ObjectFilter::AttachedToPlayer(..)
        | ir::ObjectFilter::Extreme { .. }
        | ir::ObjectFilter::ManaSpentFrom(..)
        | ir::ObjectFilter::SharesColorWith(..)
        | ir::ObjectFilter::ChosenFilter
        | ir::ObjectFilter::SharesColorWithAny(..)
        | ir::ObjectFilter::History { .. }
        | ir::ObjectFilter::ManaSpent { .. }
        | ir::ObjectFilter::AlternateCostPaid(..)
        | ir::ObjectFilter::ManaCostIs(..)
        | ir::ObjectFilter::ManaSymbolInCost(..)
        | ir::ObjectFilter::BlockingAny(..)
        | ir::ObjectFilter::BlockedByAny(..)
        | ir::ObjectFilter::PairedWith(..)
        | ir::ObjectFilter::BandedWith(..)
        | ir::ObjectFilter::AttachedCount { .. }
        | ir::ObjectFilter::ProtectedBy(..)
        | ir::ObjectFilter::NameFirstPrintedIn(..)
        | ir::ObjectFilter::InStartingDeck(..)
        | ir::ObjectFilter::CanTargetOnly(..)
        | ir::ObjectFilter::WouldDestroy(..)
        | ir::ObjectFilter::TargetableBy(..)
        | ir::ObjectFilter::CouldEnchant(..)
        | ir::ObjectFilter::CouldProduce(..)
        | ir::ObjectFilter::CouldProduceManaOf(..)
        | ir::ObjectFilter::ExiledBy { .. }
        | ir::ObjectFilter::Noted(..)
        | ir::ObjectFilter::ChosenBy { .. }
        | ir::ObjectFilter::ChosenOn { .. }
        | ir::ObjectFilter::DraftNoted(..)
        | ir::ObjectFilter::InPile(..)
        | ir::ObjectFilter::InSector(..)
        | ir::ObjectFilter::NthChosen(..)
        | ir::ObjectFilter::AttackingSame(..)
        | ir::ObjectFilter::CastFromAmong(..)
        | ir::ObjectFilter::SharesTypeFrom { .. }
        | ir::ObjectFilter::SameCard(..)
        | ir::ObjectFilter::SharesMostCommonColor(..)
        | ir::ObjectFilter::TargetCount(..)
        | ir::ObjectFilter::MostCommonCreatureTypeIn(..)
        | ir::ObjectFilter::SharesColorWithMana(..)
        | ir::ObjectFilter::ManaCostPayableWith(..)
        | ir::ObjectFilter::TargetedBy(..)
        | ir::ObjectFilter::ColorOutsideCommanderIdentity(..)
        | ir::ObjectFilter::CouldBeEnchantedBy(..)
        | ir::ObjectFilter::CreatedWith(..)
        | ir::ObjectFilter::AssimilatedWith(..)
        | ir::ObjectFilter::CommanderOf(..)
        | ir::ObjectFilter::NameMatches(..)
        | ir::ObjectFilter::RepresentsCharacter(..)
        | ir::ObjectFilter::PrintingHas(..)
        | ir::ObjectFilter::CastPaymentParticipant { .. }
        | ir::ObjectFilter::HasUnsharedCreatureTypeFrom { .. }
        | ir::ObjectFilter::RepresentsAnimal(..)
        | ir::ObjectFilter::RepresentsCharacterTrait(..)
        | ir::ObjectFilter::NameFromChoice(..)
        | ir::ObjectFilter::IllustratedByChoice(..)
        | ir::ObjectFilter::SharesPlaneAffiliationColor { .. }
        | ir::ObjectFilter::HasReminderText
        | ir::ObjectFilter::MatchesAnyCreatureType { .. }
        | ir::ObjectFilter::ControlledContinuouslySince { .. }
        | ir::ObjectFilter::HasDefinedCharacteristics
        | ir::ObjectFilter::HasBasicLandType => Err(refuse(lowering)),
    }
}

/// "Can't attack unless defending player controls an Island" (rule
/// 508.1c): the defender is a player who does not control a permanent of
/// the basic land type.
fn defender_controls_basic_land(
    lowering: &mut Lowering,
    defenders: &ir::AttackDefenders,
) -> Lowered<Rule> {
    // `attack_eligibility` reads one fact of a defender, and the static
    // attack restriction names the source's controller only.
    let part = match defenders {
        ir::AttackDefenders::DefendingPlayers(..) => {
            "attack restriction by this fact of a defender"
        }
        ir::AttackDefenders::Players(..)
        | ir::AttackDefenders::PlayersAttackedAlone(..)
        | ir::AttackDefenders::PlayersAndPlaneswalkers(..) => {
            "attack ban that protects these players"
        }
        ir::AttackDefenders::Any | ir::AttackDefenders::Objects(..) => {
            "attack ban that protects described permanents"
        }
    };
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse("AttackDefenders", defenders, NodeCapability::Engine(part))
    };
    let ir::AttackDefenders::DefendingPlayers(ir::PlayerSet::Matching { binding, condition }) =
        defenders
    else {
        return Err(refuse(lowering));
    };
    let ir::Condition::Not(condition) = condition.as_ref() else {
        return Err(refuse(lowering));
    };
    // The defender controls at least one permanent with the land type.
    let ir::Condition::Compare {
        left: ir::Expr::CountObjects(objects),
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::GreaterOrEqual,
                value: ir::Expr::Constant(1),
            },
    } = condition.as_ref()
    else {
        return Err(refuse(lowering));
    };
    let ir::ObjectSet::Zone {
        scope:
            ir::ZoneScope::Players {
                zone: ir::EventZone::Battlefield,
                players: ir::PlayerSet::One(ir::PlayerRef::Bound(player)),
            },
        kind: ir::ObjectKind::Permanent,
        filter: ir::ObjectFilter::Subtype(subtype),
    } = objects.as_ref()
    else {
        return Err(refuse(lowering));
    };
    if player.0 != binding.0 {
        return Err(refuse(lowering));
    }
    vocabulary::basic_land_type_name(subtype)
        .and_then(|name| {
            BasicLandType::ALL
                .into_iter()
                .find(|land| land.oracle_name() == name)
        })
        .map(Rule::CantAttackUnlessDefenderControls)
        .ok_or_else(|| refuse(lowering))
}

/// A restriction on how many creatures take part in combat.
fn combat_group(
    lowering: &mut Lowering,
    printed: &ir::RuleChange,
    role: &ir::CombatRole,
    participants: &ir::ObjectFilter,
    others_only: bool,
    comparison: &ir::Comparison,
    amount: i64,
) -> Lowered<Rule> {
    let participation = |role: &ir::CombatRole| match role {
        ir::CombatRole::Attacker => Some(CombatParticipationRole::Attacker),
        ir::CombatRole::Blocker => Some(CombatParticipationRole::Blocker),
        ir::CombatRole::BlockedAttacker => None,
    };
    let lowered = match (role, participants, others_only, comparison, amount) {
        // "Can't be blocked by more than one creature" (rule 509.1b).
        (
            ir::CombatRole::BlockedAttacker,
            ir::ObjectFilter::Any,
            false,
            ir::Comparison::LessOrEqual,
            1,
        ) => Some(Rule::CantBeBlockedByMoreThanOne),
        (
            ir::CombatRole::BlockedAttacker,
            ir::ObjectFilter::CardType(CardType::Creature),
            false,
            ir::Comparison::GreaterOrEqual,
            3,
        ) => Some(Rule::AtLeastThreeBlockers),
        // "No more than N creatures can attack (or block) each combat".
        (
            role @ (ir::CombatRole::Attacker | ir::CombatRole::Blocker),
            ir::ObjectFilter::Any,
            false,
            ir::Comparison::LessOrEqual,
            limit,
        ) => u8::try_from(limit)
            .ok()
            .filter(|limit| (1..=vizier_rules::MAXIMUM_ATTACK_CAP).contains(limit))
            .map(|limit| {
                Rule::Prohibit(vizier_rules::ProhibitedAct::DeclaredAtMost(
                    vizier_rules::DeclarationCap {
                        limit,
                        blocking: matches!(role, ir::CombatRole::Blocker),
                    },
                ))
            }),
        (ir::CombatRole::Attacker, ir::ObjectFilter::Any, false, ir::Comparison::Equal, 1) => {
            Some(Rule::AttacksAlone)
        }
        // A participating source counts itself, so a total over one needs
        // one other attacker or blocker: "can't attack alone".
        (role, ir::ObjectFilter::Any, false, ir::Comparison::Greater, 1) => {
            participation(role).map(|role| Rule::Participation(role, 1))
        }
        (
            role,
            ir::ObjectFilter::CardType(CardType::Creature),
            true,
            ir::Comparison::GreaterOrEqual,
            minimum,
        ) => participation(role)
            .zip(u16::try_from(minimum).ok().filter(|minimum| *minimum > 0))
            .map(|(role, minimum)| Rule::Participation(role, minimum)),
        _ => None,
    };
    lowered.ok_or_else(|| lowering.refuse(TYPE, printed, gap::group(role, participants)))
}

impl Rule {
    /// Whether the rule is a prohibition about the object that receives it.
    pub(super) const fn is_of_recipient(&self) -> bool {
        if let Self::Prohibit(act) = self {
            act.is_of_recipient()
        } else {
            false
        }
    }
}

impl Rule {
    /// The restrictions of the rule in order, each with its operands.
    fn restrictions(self) -> Vec<(RestrictionKind, Vec<i64>)> {
        let none = |kind| vec![(kind, Vec::new())];
        match self {
            Self::LandwalkDoesNotApply | Self::Prohibit(..) | Self::Uncopiable => Vec::new(),
            Self::AttackDespiteDefender => none(RestrictionKind::CanAttackAsThoughNoDefender),
            Self::DoesNotUntap => none(RestrictionKind::DoesNotUntapSource),
            Self::MayChooseNotToUntap => none(RestrictionKind::MayChooseNotToUntapSource),
            Self::AttacksEachCombat => none(RestrictionKind::AttacksEachCombatIfAble),
            Self::BlocksEachCombat => none(RestrictionKind::BlocksEachCombatIfAble),
            Self::Goaded => none(RestrictionKind::Goaded),
            Self::CantAttackController => none(RestrictionKind::CantAttackSourceController),
            Self::CantAttackControllerOrPlaneswalkers => {
                none(RestrictionKind::CantAttackSourceControllerOrPlaneswalkers)
            }
            Self::AttacksAttachedController => {
                none(RestrictionKind::AttacksAttachedControllerEachCombatIfAble)
            }
            Self::MustBeBlockedByAllFlying => none(RestrictionKind::MustBeBlockedByAllFlying),
            Self::MustBeBlockedByAllAble => none(RestrictionKind::MustBeBlockedByAllAble),
            Self::MustBeBlockedIfAble => none(RestrictionKind::MustBeBlockedIfAble),
            Self::CantBeBlocked => none(RestrictionKind::CantBeBlocked),
            Self::CantBeBlockedByWalls => none(RestrictionKind::CantBeBlockedByWalls),
            Self::BlockableOnlyByWalls => none(RestrictionKind::BlockableOnlyByWalls),
            Self::BlockableOnlyByWallsOrFlying => {
                none(RestrictionKind::BlockableOnlyByWallsOrFlying)
            }
            Self::BlockableOnlyByArtifactOrColor(color) => vec![(
                RestrictionKind::BlockableOnlyByPermanentTypesOrColor,
                vec![
                    i64::from(
                        PermanentType::Artifact.runtime_bit()
                            | PermanentType::Creature.runtime_bit(),
                    ),
                    i64::from(color.runtime_bit()),
                ],
            )],
            Self::CantBeBlockedByKeyword(keyword) => vec![(
                RestrictionKind::CantBeBlockedByKeyword,
                vec![keyword.runtime_tag()],
            )],
            Self::CantBeBlockedByArtifactCreatures => vec![(
                RestrictionKind::CantBeBlockedByPermanentTypes,
                vec![i64::from(
                    PermanentType::Artifact.runtime_bit() | PermanentType::Creature.runtime_bit(),
                )],
            )],
            Self::CantBeBlockedByColor(color) => vec![(
                RestrictionKind::CantBeBlockedByColors,
                vec![i64::from(color.runtime_bit())],
            )],
            Self::CantBeBlockedByPowerAtLeast(power) => {
                vec![(
                    RestrictionKind::CantBeBlockedByBlockerPowerAtLeast,
                    vec![power],
                )]
            }
            Self::CantBeBlockedByPowerAtMost(power) => {
                vec![(
                    RestrictionKind::CantBeBlockedByBlockerPowerAtMost,
                    vec![power],
                )]
            }
            Self::CantBeBlockedByMoreThanOne => none(RestrictionKind::CantBeBlockedByMoreThanOne),
            Self::BlockedOnlyByAll => none(RestrictionKind::BlockedOnlyByAll),
            Self::BlockersMustBeCreatures | Self::AtLeastThreeBlockers => {
                none(RestrictionKind::CantBeBlockedExceptByThreeOrMore)
            }
            // This rule needs the affected blocker predicate before it has
            // an engine restriction; standalone source rules refuse it.
            Self::CantBlockSource => unreachable!("requires a blocker predicate"),
            Self::CantBlock => vec![(
                RestrictionKind::CantBlockAttackerPowerAtLeast,
                vec![i64::MIN],
            )],
            Self::CantBlockPowerAtLeast(power) => {
                vec![(RestrictionKind::CantBlockAttackerPowerAtLeast, vec![power])]
            }
            Self::CantBlockColorPowerAtLeast(color, power) => vec![(
                RestrictionKind::CantBlockAttackerColorPowerAtLeast,
                vec![power, i64::from(color.runtime_bit())],
            )],
            Self::CanBlockOnlyFlying => none(RestrictionKind::CanBlockOnlyFlying),
            Self::CombatDamageUsingToughness => {
                none(RestrictionKind::AssignCombatDamageUsingToughness)
            }
            Self::MayAssignAsUnblocked => none(RestrictionKind::MayAssignCombatDamageAsUnblocked),
            Self::UnlimitedBlockCapacity => none(RestrictionKind::CanBlockAnyNumber),
            Self::BlockCapacityPerEquipment => none(RestrictionKind::BlockCapacityPerEquipment),
            Self::TapPowerBonus { crew, saddle } => vec![(
                RestrictionKind::TapPowerBonus,
                vec![i64::from(crew), i64::from(saddle)],
            )],
            Self::AdditionalBlockCapacity(additional) => vec![(
                RestrictionKind::AdditionalBlockCapacity,
                vec![i64::from(additional)],
            )],
            Self::CantAttack => none(RestrictionKind::CantAttack),
            Self::CantAttackOwner => none(RestrictionKind::CantAttackOwner),
            Self::CantAttackOwnerOrPlaneswalkers => {
                none(RestrictionKind::CantAttackOwnerOrPlaneswalkers)
            }
            Self::CantAttackPlayerItAttacked => none(RestrictionKind::CantAttackPlayerItAttacked),
            Self::CantAttackUntappedDefender(power) => vec![(
                RestrictionKind::CantAttackIfDefenderControlsUntappedCreaturePowerAtLeast,
                vec![power],
            )],
            Self::CantAttackUnlessDefenderControls(land) => vec![(
                RestrictionKind::CantAttackUnlessDefenderControlsBasicLand,
                vec![i64::from(land.runtime_bit())],
            )],
            Self::CantBlockPowerUnlessPaid(power, cost) => vec![(
                RestrictionKind::CantBlockAttackerPowerAtLeastUnlessPaid,
                vec![power, i64::from(cost)],
            )],
            Self::AttacksAlone => none(RestrictionKind::AttacksAlone),
            Self::IgnoreSummoningSickness => none(RestrictionKind::CanAttackAsThoughHaste),
            Self::CantBlockUnlessControllerPays(cost) => vec![(
                RestrictionKind::CantBlockUnlessControllerPays,
                vec![i64::from(cost)],
            )],
            Self::CantAttackUnlessControllerPays(cost) => vec![(
                RestrictionKind::CantAttackUnlessControllerPays,
                vec![i64::from(cost)],
            )],
            Self::CantAttackControllerUnlessPaid {
                cost,
                player,
                planeswalkers,
            } => vec![(
                match (player, planeswalkers) {
                    (true, false) => RestrictionKind::CantAttackSourceControllerUnlessPaid,
                    (true, true) => {
                        RestrictionKind::CantAttackSourceControllerOrPlaneswalkersUnlessPaid
                    }
                    // `charged_defenders` states at least one of the two.
                    (false, _) => {
                        RestrictionKind::CantAttackSourceControllersPlaneswalkersUnlessPaid
                    }
                },
                vec![i64::from(cost)],
            )],
            Self::CantBlockControllersCreaturesUnlessPaid { amount, unit } => vec![(
                RestrictionKind::CantBlockSourceControllersCreaturesUnlessPaid,
                vec![i64::from(amount), i64::from(unit.tag())],
            )],
            Self::CantActivateAbilities => none(RestrictionKind::CantActivateAbilities),
            Self::TargetingByColor(origin, color) => vec![(
                RestrictionKind::CantBeTargetedByColor,
                vec![origin.runtime_tag(), i64::from(color.runtime_bit())],
            )],
            Self::TargetingBySpell
            | Self::TargetingByAbilityOf(..)
            | Self::AuraAttachment { .. }
            | Self::CantGainControlByOthers => {
                unreachable!("attached restrictions use the selected-effect builder")
            }
            Self::Participation(CombatParticipationRole::Attacker, minimum) => vec![(
                RestrictionKind::CantAttackUnlessOtherCreaturesAttack,
                vec![i64::from(minimum)],
            )],
            Self::Participation(CombatParticipationRole::Blocker, minimum) => vec![(
                RestrictionKind::CantBlockUnlessOtherCreaturesBlock,
                vec![i64::from(minimum)],
            )],
            Self::Uncounterable => none(RestrictionKind::SpellCantBeCountered),
        }
    }

    /// Emit the rule's restrictions, each beside the constants it reads.
    pub(super) fn emit(self, emitter: &mut Emitter) {
        if matches!(self, Self::LandwalkDoesNotApply) {
            let subtype = emitter.register(ValueType::Subtype);
            emitter.push(Operation::ConstSubtype {
                out: subtype,
                value: vizier_content_magic::NO_LANDWALK_SUBTYPE.to_owned(),
            });
            emitter.push(Operation::EmitRestriction {
                kind: RestrictionKind::LandwalkSubtype,
                inputs: vec![subtype],
            });
            return;
        }
        let act = if let Self::Prohibit(act) = self {
            Some(act)
        } else {
            matches!(self, Self::Uncopiable).then_some(vizier_rules::ProhibitedAct::Change(
                vizier_rules::ObjectChange::BeCopied,
            ))
        };
        if let Some(act) = act {
            emitter.push(Operation::EmitProhibition {
                act,
                predicate: None,
                inputs: Vec::new(),
            });
            return;
        }
        for (kind, values) in self.restrictions() {
            let inputs = values
                .into_iter()
                .map(|value| emitter.constant(value))
                .gather();
            emitter.push(Operation::EmitRestriction { kind, inputs });
        }
    }

    /// The catalog's effect for a rule of the source itself, or `None`
    /// when the catalog holds no such rule for the source.
    pub(super) fn source_effect(
        self,
        creature: &StaticPermanentSelector,
        bare: &StaticPermanentSelector,
    ) -> Option<EffectSpec> {
        let wrap = |effect| Some(EffectSpec::StaticEffectDiscardMayTopdeck(effect));
        match self {
            Self::DoesNotUntap => Some(EffectSpec::StaticUntapRestriction(
                UntapRestrictionSubject::Source,
            )),
            Self::MayChooseNotToUntap => Some(EffectSpec::StaticOptionalSourceUntap),
            Self::AttacksEachCombat => Some(EffectSpec::StaticAttacksEachCombatIfAble),
            Self::AttacksAlone => Some(EffectSpec::StaticSelectedPermanentEffects {
                selector: bare.clone(),
                effects: vec![StaticPermanentEffect::RestrictAttackersToAlone],
            }),
            Self::MustBeBlockedByAllAble => {
                Some(EffectSpec::StaticAttachedMustBeBlockedByAllAble {
                    selector: creature.clone(),
                    flying_only: false,
                })
            }
            Self::MustBeBlockedIfAble => wrap(StaticRuleEffect::MustBeBlockedIfAble),
            Self::CantBeBlocked => Some(EffectSpec::StaticCantBeBlockedByWalls(
                BlockProhibition::All,
            )),
            Self::CantBeBlockedByWalls => Some(EffectSpec::StaticCantBeBlockedByWalls(
                BlockProhibition::Walls,
            )),
            Self::BlockableOnlyByWallsOrFlying => {
                wrap(StaticRuleEffect::BlockableOnlyByWallsOrFlying)
            }
            Self::CantBeBlockedByKeyword(keyword) => {
                Some(EffectSpec::StaticCantBeBlockedByPermanentTypes {
                    restriction: BlockerRestrictionSpec::Keyword(keyword),
                })
            }
            Self::CantBeBlockedByArtifactCreatures => {
                Some(EffectSpec::StaticCantBeBlockedByPermanentTypes {
                    restriction: BlockerRestrictionSpec::PermanentTypes(vec![
                        PermanentType::Artifact,
                        PermanentType::Creature,
                    ]),
                })
            }
            Self::CantBeBlockedByPowerAtLeast(power) => {
                wrap(StaticRuleEffect::CantBeBlockedByBlockerPowerAtLeast(power))
            }
            Self::CantBeBlockedByPowerAtMost(power) => {
                wrap(StaticRuleEffect::CantBeBlockedByBlockerPowerAtMost(power))
            }
            Self::CantBeBlockedByMoreThanOne => wrap(StaticRuleEffect::CantBeBlockedByMoreThanOne),
            Self::CantBlock => Some(EffectSpec::StaticBlockPowerRestriction(
                BlockPowerRestriction::Any,
            )),
            Self::CantBlockPowerAtLeast(minimum_power) => {
                Some(EffectSpec::StaticBlockPowerRestriction(
                    BlockPowerRestriction::MinimumPower(minimum_power),
                ))
            }
            Self::CantBlockColorPowerAtLeast(color, minimum_power) => {
                Some(EffectSpec::StaticBlockPowerRestriction(
                    BlockPowerRestriction::MinimumPowerForColor {
                        minimum_power,
                        color,
                    },
                ))
            }
            Self::CanBlockOnlyFlying => wrap(StaticRuleEffect::CanBlockOnlyFlying),
            Self::CantAttackUntappedDefender(minimum) => {
                Some(EffectSpec::AttackIfDefenderControlsUntappedCreaturePowerAtLeast(minimum))
            }
            Self::CantAttackUnlessDefenderControls(land) => Some(
                EffectSpec::StaticAttackUnlessDefenderControlsBasicLand(land),
            ),
            Self::Participation(role, minimum_other_creatures) => {
                Some(EffectSpec::StaticSelectedPermanentEffects {
                    selector: bare.clone(),
                    effects: vec![StaticPermanentEffect::CombatParticipationRequirement {
                        role,
                        minimum_other_creatures,
                    }],
                })
            }
            Self::LandwalkDoesNotApply
            | Self::BlocksEachCombat
            | Self::Goaded
            | Self::CantBlockSource
            | Self::CantBlockPowerUnlessPaid(..)
            | Self::AttacksAttachedController
            | Self::MustBeBlockedByAllFlying
            | Self::IgnoreSummoningSickness
            | Self::BlockableOnlyByWalls
            | Self::BlockableOnlyByArtifactOrColor(..)
            | Self::CantBeBlockedByColor(..)
            | Self::BlockersMustBeCreatures
            | Self::AtLeastThreeBlockers
            | Self::BlockedOnlyByAll
            | Self::CantAttack
            | Self::CantAttackOwner
            | Self::CantAttackOwnerOrPlaneswalkers
            | Self::CantAttackPlayerItAttacked
            | Self::CantAttackController
            | Self::CantAttackControllerOrPlaneswalkers
            | Self::CantAttackUnlessControllerPays(..)
            | Self::CantAttackControllerUnlessPaid { .. }
            | Self::CantBlockControllersCreaturesUnlessPaid { .. }
            | Self::CantBlockUnlessControllerPays(..)
            | Self::CantActivateAbilities
            | Self::TapPowerBonus { .. }
            | Self::AdditionalBlockCapacity(..)
            | Self::BlockCapacityPerEquipment
            | Self::MayAssignAsUnblocked
            | Self::UnlimitedBlockCapacity
            | Self::CombatDamageUsingToughness
            | Self::Uncounterable
            | Self::Uncopiable
            | Self::TargetingBySpell
            | Self::TargetingByColor(..)
            | Self::TargetingByAbilityOf(..)
            | Self::AuraAttachment { .. }
            | Self::CantGainControlByOthers
            | Self::Prohibit(..)
            | Self::AttackDespiteDefender => None,
        }
    }

    /// The catalog's selected-permanent effect of the rule for the object
    /// an Aura or Equipment is attached to.
    pub(super) fn attached_effect(self) -> Option<StaticPermanentEffect> {
        match self {
            Self::TargetingByColor(origin, color) => {
                Some(StaticPermanentEffect::RestrictTargetingByColor { origin, color })
            }
            Self::CantGainControlByOthers => {
                Some(StaticPermanentEffect::RestrictControllerChangeToOtherPlayers)
            }
            Self::AttacksAlone => Some(StaticPermanentEffect::RestrictAttackersToAlone),
            Self::TargetingBySpell => {
                Some(StaticPermanentEffect::RestrictTargetingByPermanentTypes {
                    origin: crate::StaticTargetingOrigin::Spell,
                    permanent_types: vec![],
                })
            }
            Self::TargetingByAbilityOf(kind) => {
                Some(StaticPermanentEffect::RestrictTargetingByPermanentTypes {
                    origin: crate::StaticTargetingOrigin::Ability,
                    permanent_types: vec![kind],
                })
            }
            Self::AuraAttachment {
                exempt_source,
                preserve_existing,
            } => Some(StaticPermanentEffect::RestrictAuraAttachment {
                source_attachment_exempt: exempt_source,
                preserve_existing,
            }),
            Self::UnlimitedBlockCapacity => Some(StaticPermanentEffect::CanBlockAnyNumber),
            Self::AttacksEachCombat => Some(StaticPermanentEffect::RequireAttackEachCombatIfAble),
            Self::CantAttackController => {
                Some(StaticPermanentEffect::RestrictAttackOfSourceController)
            }
            Self::CantAttackControllerOrPlaneswalkers => {
                Some(StaticPermanentEffect::RestrictAttackOfSourceControllerOrPlaneswalkers)
            }
            Self::CantBeBlockedByColor(color) => {
                Some(StaticPermanentEffect::RestrictBlockersByColor(color))
            }
            Self::BlockableOnlyByArtifactOrColor(color) => Some(
                StaticPermanentEffect::RestrictBlockersByPermanentTypesOrColor {
                    permanent_types: vec![PermanentType::Artifact, PermanentType::Creature],
                    color,
                },
            ),
            Self::CantBeBlockedByArtifactCreatures => {
                Some(StaticPermanentEffect::RestrictBlockersByPermanentTypes(
                    vec![PermanentType::Artifact, PermanentType::Creature],
                ))
            }
            Self::CantBeBlockedByPowerAtLeast(minimum_power) => {
                Some(StaticPermanentEffect::RestrictBlockersByPowerAtLeast { minimum_power })
            }
            Self::CombatDamageUsingToughness => {
                Some(StaticPermanentEffect::AssignCombatDamageEqualToToughness)
            }
            Self::CantAttack => Some(StaticPermanentEffect::RestrictAttacking),
            Self::CantBlock => Some(StaticPermanentEffect::RestrictBlocking),
            Self::CantActivateAbilities => Some(StaticPermanentEffect::RestrictActivatedAbilities),
            Self::CantBlockUnlessControllerPays(generic_cost) => {
                Some(StaticPermanentEffect::RestrictBlockUnlessControllerPays { generic_cost })
            }
            Self::CantAttackUnlessControllerPays(generic_cost) => {
                Some(StaticPermanentEffect::RestrictAttackUnlessControllerPays { generic_cost })
            }
            Self::CantAttackControllerUnlessPaid {
                cost,
                player,
                planeswalkers,
            } => Some(
                StaticPermanentEffect::RestrictAttackOfSourceControllerUnlessPaid {
                    generic_cost: cost,
                    player,
                    planeswalkers,
                },
            ),
            Self::LandwalkDoesNotApply
            | Self::CantBlockSource
            | Self::AttacksAttachedController
            | Self::MustBeBlockedByAllFlying
            | Self::IgnoreSummoningSickness
            | Self::CantBlockPowerUnlessPaid(..)
            | Self::CantBlockControllersCreaturesUnlessPaid { .. }
            | Self::DoesNotUntap
            | Self::BlocksEachCombat
            | Self::Goaded
            | Self::MayChooseNotToUntap
            | Self::MustBeBlockedByAllAble
            | Self::MustBeBlockedIfAble
            | Self::CantBeBlocked
            | Self::CantBeBlockedByWalls
            | Self::BlockableOnlyByWalls
            | Self::BlockableOnlyByWallsOrFlying
            | Self::CantBeBlockedByKeyword(..)
            | Self::CantBeBlockedByPowerAtMost(..)
            | Self::CantBeBlockedByMoreThanOne
            | Self::BlockersMustBeCreatures
            | Self::AtLeastThreeBlockers
            | Self::BlockedOnlyByAll
            | Self::CantBlockPowerAtLeast(..)
            | Self::CantBlockColorPowerAtLeast(..)
            | Self::CanBlockOnlyFlying
            | Self::CantAttackUnlessDefenderControls(..)
            | Self::CantAttackUntappedDefender(..)
            | Self::CantAttackOwner
            | Self::CantAttackOwnerOrPlaneswalkers
            | Self::CantAttackPlayerItAttacked
            | Self::Participation(..)
            | Self::TapPowerBonus { .. }
            | Self::AdditionalBlockCapacity(..)
            | Self::BlockCapacityPerEquipment
            | Self::MayAssignAsUnblocked
            | Self::Uncounterable
            | Self::Uncopiable
            | Self::Prohibit(..)
            | Self::AttackDespiteDefender => None,
        }
    }
}

/// The catalog's effects for the rules of the source itself, and its
/// restrictions. The catalog reads a rule from one effect, so rules beside
/// others are held only in the supported combinations.
pub(super) fn source_effects(
    rules: &[Rule],
    creature: &StaticPermanentSelector,
    bare: &StaticPermanentSelector,
) -> Option<Vec<EffectSpec>> {
    match rules {
        // "Can't be blocked except by three or more creatures" reads two
        // rules as one.
        [Rule::BlockersMustBeCreatures, Rule::AtLeastThreeBlockers]
        | [Rule::AtLeastThreeBlockers, Rule::BlockersMustBeCreatures] => {
            Some(vec![EffectSpec::StaticEffectDiscardMayTopdeck(
                StaticRuleEffect::CantBeBlockedExceptByThreeOrMore,
            )])
        }
        [rule] => Some(vec![rule.source_effect(creature, bare)?]),
        // "Can't attack or block alone" reads two participation rules as
        // one effect.
        [
            Rule::Participation(CombatParticipationRole::Attacker, 1),
            Rule::Participation(CombatParticipationRole::Blocker, 1),
        ] => Some(vec![EffectSpec::StaticSelectedPermanentEffects {
            selector: bare.clone(),
            effects: vec![
                StaticPermanentEffect::CombatParticipationRequirement {
                    role: CombatParticipationRole::Attacker,
                    minimum_other_creatures: 1,
                },
                StaticPermanentEffect::CombatParticipationRequirement {
                    role: CombatParticipationRole::Blocker,
                    minimum_other_creatures: 1,
                },
            ],
        }]),
        _ => None,
    }
}

/// The static rule of a player who ignores the hexproof of the creatures of
/// opponents.
pub(super) fn ignored_creature_hexproof_program() -> vizier_rules::Program {
    let mut emitter = Emitter::default();
    emitter.push(Operation::EmitRestriction {
        kind: RestrictionKind::ControllerIgnoresOpponentsCreatureHexproof,
        inputs: Vec::new(),
    });
    emitter.finish(ProgramKind::ContinuousContribution)
}

/// The restrictions of a rule list, in order, without the second half of a
/// pair that one restriction holds.
pub(super) fn emit_all(rules: &[Rule], emitter: &mut Emitter) {
    if matches!(
        rules,
        [Rule::BlockersMustBeCreatures, Rule::AtLeastThreeBlockers]
            | [Rule::AtLeastThreeBlockers, Rule::BlockersMustBeCreatures]
    ) {
        rules[0].emit(emitter);
        return;
    }
    for rule in rules {
        rule.emit(emitter);
    }
}

/// Decode each typed restriction operand accepted by the ignore permission.
pub(super) fn ignored_rules(operand: &ir::Operand) -> Option<Vec<Rule>> {
    let ir::Operand::List(items) = operand else {
        return None;
    };
    let mut rules = Vec::new();
    for item in items {
        let ir::Operand::Term {
            family,
            form,
            operands,
        } = item
        else {
            return None;
        };
        if family != "PermanentRule" || !operands.is_empty() {
            return None;
        }
        let rule = match form.as_str() {
            "CantAttack" => Rule::CantAttack,
            "CantBlock" => Rule::CantBlock,
            "AbilitiesCantBeActivated" => Rule::CantActivateAbilities,
            _ => return None,
        };
        if rules.contains(&rule) {
            return None;
        }
        rules.push(rule);
    }
    (!rules.is_empty()).then_some(rules)
}

/// The contribution that states one rule on the object that an Aura or
/// Equipment is attached to (rules 613.1 and 613.11). `None` is a rule that
/// the engine reads from no contribution of that object.
pub(super) fn attached_contribution(
    rule: Rule,
    selector: &StaticPermanentSelector,
) -> Option<NodeStatic> {
    let creature = selector.permanent_types == [PermanentType::Creature];
    // Attacking and blocking already require a creature under the combat
    // rules, so these three apply to a host of any type.
    let any_host = matches!(
        rule,
        Rule::DoesNotUntap
            | Rule::BlocksEachCombat
            | Rule::Goaded
            | Rule::CantAttack
            | Rule::CantBlock
            | Rule::CantActivateAbilities
            | Rule::Prohibit(..)
    );
    if !creature && !any_host {
        return None;
    }
    // The engine reads these from the contribution's program alone.
    if matches!(
        rule,
        Rule::CantBeBlockedByMoreThanOne
            | Rule::BlocksEachCombat
            | Rule::Goaded
            | Rule::AdditionalBlockCapacity(..)
            | Rule::MustBeBlockedIfAble
            | Rule::Participation(..)
            | Rule::Prohibit(..)
            | Rule::AttackDespiteDefender
            | Rule::MayAssignAsUnblocked
    ) {
        let mut emitter = Emitter::default();
        rule.emit(&mut emitter);
        return Some(selected_contribution(
            selector.clone(),
            emitter.finish(ProgramKind::ContinuousContribution),
            Vec::new(),
            false,
        ));
    }
    // "Can't be blocked by creatures with ..." is the block prohibition over
    // the shared predicate, on the contribution that selects the host.
    let blockers = if let Rule::CantBeBlockedByKeyword(keyword) = rule {
        Some(vizier_rules::ObjectPredicate::Keyword(
            keyword.runtime_tag(),
        ))
    } else if let Rule::CantBeBlockedByPowerAtMost(power) = rule {
        Some(vizier_rules::ObjectPredicate::Compare {
            number: vizier_rules::ObjectNumber::Power,
            comparison: vizier_rules::IntegerComparison::LessThanOrEqual,
            value: power,
        })
    } else {
        None
    };
    if let Some(predicate) = blockers {
        let mut emitter = Emitter::default();
        emitter.push(Operation::EmitProhibition {
            act: vizier_rules::ProhibitedAct::BlockAffected,
            predicate: Some(predicate),
            inputs: Vec::new(),
        });
        return Some(selected_contribution(
            selector.clone(),
            emitter.finish(ProgramKind::ContinuousContribution),
            Vec::new(),
            false,
        ));
    }
    // The catalog holds the first three as effects of their own.
    let effect = if rule == Rule::DoesNotUntap {
        EffectSpec::StaticUntapRestriction(UntapRestrictionSubject::AttachedObject)
    } else if rule == Rule::BlockableOnlyByWalls {
        EffectSpec::StaticAttachedBlockableOnlyByWalls {
            selector: selector.clone(),
        }
    } else if rule == Rule::MustBeBlockedByAllAble {
        EffectSpec::StaticAttachedMustBeBlockedByAllAble {
            selector: selector.clone(),
            flying_only: false,
        }
    } else {
        EffectSpec::StaticSelectedPermanentEffects {
            selector: selector.clone(),
            effects: vec![rule.attached_effect()?],
        }
    };
    let mut emitter = Emitter::default();
    // The catalog's attached untap restriction names the attached object.
    if rule == Rule::DoesNotUntap {
        emitter.push(Operation::EmitRestriction {
            kind: RestrictionKind::DoesNotUntapAttachedObject,
            inputs: Vec::new(),
        });
    } else {
        rule.emit(&mut emitter);
    }
    Some(NodeStatic {
        contribution: None,
        effects: vec![effect],
        program: emitter.finish(ProgramKind::ContinuousContribution),
        zones: None,
        grant: None,
        additional_costs: Vec::new(),
        event_body: None,
    })
}

/// "... don't untap during their controllers' untap steps" over permanents
/// that the shared predicate describes (rule 502.3). The inputs of the
/// program are subtype words alone.
pub(super) fn described_untap(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
) -> Lowered<Program> {
    let mut scope = Scope::default();
    scope.bindings.source = super::bindings::SourceBinding::Available;
    let reads = filter::Reads {
        source: true,
        ..filter::Reads::default()
    };
    let lowered = filter::lower_reading(lowering, &mut scope, reads, filter)?;
    // Subtype words, then at most the source whose entry choice is read.
    let words = lowered
        .inputs
        .iter()
        .enumerate()
        .all(|(index, input)| match input {
            filter::Input::Subtype(_) => true,
            filter::Input::Source => index + 1 == lowered.inputs.len(),
            filter::Input::Controller
            | filter::Input::Register(_)
            | filter::Input::ChosenX
            | filter::Input::Counted(_)
            | filter::Input::SourceSuccessor
            | filter::Input::EventSuccessor
            | filter::Input::DefendingPlayer
            | filter::Input::ActivePlayer
            | filter::Input::EventObject(_)
            | filter::Input::ControllerGraveyardSize
            | filter::Input::EventAmount
            | filter::Input::EventPlayer => false,
        });
    let supported = lowered
        .predicate
        .as_ref()
        .is_none_or(vizier_content_magic::untap_predicate_is_supported);
    if !words || !supported {
        return Err(lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Engine("untap restriction that tests each permanent with a predicate"),
        ));
    }
    let inputs = filter::registers(lowering, &mut scope, lowered.inputs)?;
    scope.emitter.push(Operation::EmitProhibition {
        act: vizier_rules::ProhibitedAct::UntapStep,
        predicate: lowered.predicate,
        inputs,
    });
    Ok(scope.emitter.finish(ProgramKind::ContinuousContribution))
}

/// "... enter tapped" over permanents that the shared predicate describes
/// (rule 614.1d). "You control" and "your opponents control" name the act; the
/// engine asks the predicate of the permanent as it would exist on the
/// battlefield (rule 614.12).
#[cfg(test)]
pub(super) fn described_entry(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
) -> Lowered<Program> {
    described_entry_state(lowering, filter, false)
}

/// "... enter tapped" or "... enter untapped" over permanents that the
/// shared predicate describes (rule 614.1d).
pub(super) fn described_entry_state(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
    untapped: bool,
) -> Lowered<Program> {
    let controlled = |part: &ir::ObjectFilter| {
        let ir::ObjectFilter::ControlledBy(players) = part else {
            return None;
        };
        if matches!(
            players,
            ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
        ) {
            return Some(if untapped {
                vizier_rules::ProhibitedAct::EntersTappedUnderOpponent
            } else {
                vizier_rules::ProhibitedAct::EntersUntappedUnderOpponent
            });
        }
        matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
        .then_some(if untapped {
            vizier_rules::ProhibitedAct::EntersTappedUnderController
        } else {
            vizier_rules::ProhibitedAct::EntersUntappedUnderController
        })
    };
    let parts = if let ir::ObjectFilter::AllOf(parts) = filter {
        parts.as_slice()
    } else {
        std::slice::from_ref(filter)
    };
    let mut act = if untapped {
        vizier_rules::ProhibitedAct::EntersTapped
    } else {
        vizier_rules::ProhibitedAct::EntersUntapped
    };
    let mut described = filter.clone();
    if parts.iter().filter_map(controlled).count() == 1 {
        act = parts.iter().find_map(controlled).unwrap_or(act);
        let mut rest: Vec<ir::ObjectFilter> = parts
            .iter()
            .filter(|part| controlled(part).is_none())
            .cloned()
            .gather();
        described = match (rest.len(), rest.pop()) {
            (0, _) => ir::ObjectFilter::Any,
            (1, Some(only)) => only,
            (_, last) => {
                rest.extend(last);
                ir::ObjectFilter::AllOf(rest)
            }
        };
    }
    entry_program(lowering, filter, &described, act)
}

/// A rule of the entry of the cards that `described` names. `filter` is the
/// printed filter, which a refusal names.
pub(super) fn entry_program(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
    described: &ir::ObjectFilter,
    act: vizier_rules::ProhibitedAct,
) -> Lowered<Program> {
    let mut scope = Scope::default();
    scope.bindings.source = super::bindings::SourceBinding::Available;
    let reads = filter::Reads {
        source: true,
        card_subtypes: true,
        ..filter::Reads::default()
    };
    let lowered = filter::lower_reading(lowering, &mut scope, reads, described)?;
    // Subtype words, then at most the source that "another" leaves out.
    let words = lowered
        .inputs
        .iter()
        .enumerate()
        .all(|(index, input)| match input {
            filter::Input::Subtype(_) => true,
            filter::Input::Source => index + 1 == lowered.inputs.len(),
            filter::Input::Controller
            | filter::Input::Register(_)
            | filter::Input::ChosenX
            | filter::Input::Counted(_)
            | filter::Input::EventPlayer
            | filter::Input::DefendingPlayer
            | filter::Input::ActivePlayer
            | filter::Input::EventObject(_)
            | filter::Input::ControllerGraveyardSize
            | filter::Input::EventAmount
            | filter::Input::SourceSuccessor
            | filter::Input::EventSuccessor => false,
        });
    let supported = lowered
        .predicate
        .as_ref()
        .is_none_or(vizier_content_magic::entry_predicate_is_supported);
    if !words || !supported {
        return Err(lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Engine("entry restriction by this fact of the entering permanent"),
        ));
    }
    let inputs = filter::registers(lowering, &mut scope, lowered.inputs)?;
    scope.emitter.push(Operation::EmitProhibition {
        act,
        predicate: lowered.predicate,
        inputs,
    });
    Ok(scope.emitter.finish(ProgramKind::ContinuousContribution))
}

/// What an untap restriction names among the permanents of the battlefield
/// (rule 502.3): the lands of a basic land type, and the creatures with a
/// color, with flying or without it, or with a least power.
pub(super) fn battlefield_untap(
    lowering: &mut Lowering,
    filter: &ir::ObjectFilter,
) -> Lowered<(UntapRestrictionSubject, RestrictionKind, Vec<i64>)> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "ObjectFilter",
            filter,
            NodeCapability::Engine("untap restriction that tests each permanent with a predicate"),
        )
    };
    if let ir::ObjectFilter::Subtype(subtype) = filter {
        return vocabulary::basic_land_type_name(subtype)
            .and_then(|name| {
                BasicLandType::ALL
                    .into_iter()
                    .find(|land| land.oracle_name() == name)
            })
            .map(|land_type| {
                (
                    UntapRestrictionSubject::PermanentTypeAndBasicLandType {
                        permanent_type: PermanentType::Land,
                        land_type,
                    },
                    RestrictionKind::DoesNotUntapPermanentTypeAndBasicLandType,
                    vec![
                        i64::from(PermanentType::Land.runtime_bit()),
                        i64::from(land_type.runtime_bit()),
                    ],
                )
            })
            .ok_or_else(|| refuse(lowering));
    }
    let ir::ObjectFilter::AllOf(filters) = filter else {
        return Err(refuse(lowering));
    };
    let Some(qualified) = creature_and(filters) else {
        return Err(refuse(lowering));
    };
    let creature = i64::from(PermanentType::Creature.runtime_bit());
    let flying = |filter: &ir::ObjectFilter| {
        matches!(filter, ir::ObjectFilter::HasKeyword(keyword) if matches!(
            super::granted_keyword(keyword),
            Some(GrantedKeyword::Flying)
        ))
    };
    if let ir::ObjectFilter::Color(color) = qualified {
        return match lowering.field("Color", |lowering| vocabulary::color(lowering, color))? {
            Some(color) => Ok((
                UntapRestrictionSubject::PermanentTypeAndColor {
                    permanent_type: PermanentType::Creature,
                    color,
                },
                RestrictionKind::DoesNotUntapPermanentTypeAndColor,
                vec![creature, i64::from(color.runtime_bit())],
            )),
            None => Err(refuse(lowering)),
        };
    }
    if flying(qualified) {
        return Ok((
            UntapRestrictionSubject::PermanentTypeAndKeyword {
                permanent_type: PermanentType::Creature,
                keyword: GrantedKeyword::Flying,
            },
            RestrictionKind::DoesNotUntapPermanentTypeAndKeyword,
            vec![creature, GrantedKeyword::Flying.runtime_tag()],
        ));
    }
    if let ir::ObjectFilter::Not(excluded) = qualified
        && flying(excluded)
    {
        return Ok((
            UntapRestrictionSubject::CreatureWithoutKeyword {
                keyword: GrantedKeyword::Flying,
            },
            RestrictionKind::DoesNotUntapCreatureWithoutKeyword,
            vec![creature, GrantedKeyword::Flying.runtime_tag()],
        ));
    }
    match power_bound(qualified) {
        Some(PowerBound::AtLeast(minimum_power)) => Ok((
            UntapRestrictionSubject::CreaturePowerAtLeast { minimum_power },
            RestrictionKind::DoesNotUntapCreaturePowerAtLeast,
            vec![minimum_power],
        )),
        Some(PowerBound::AtMost(..)) | None => Err(refuse(lowering)),
    }
}

/// "You may spend white mana as though it were red mana": one fixed color
/// that counts as another for its controller.
fn spend_color_as(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    rule: &ir::PlayerRule,
) -> Lowered<Program> {
    fn mana_kind(color: crate::ManaColor) -> crate::ManaKind {
        match color {
            crate::ManaColor::White => crate::ManaKind::White,
            crate::ManaColor::Blue => crate::ManaKind::Blue,
            crate::ManaColor::Black => crate::ManaKind::Black,
            crate::ManaColor::Red => crate::ManaKind::Red,
            crate::ManaColor::Green => crate::ManaKind::Green,
            crate::ManaColor::Colorless => crate::ManaKind::Colorless,
        }
    }
    if let ir::PlayerRule::SpendColorAs {
        color,
        as_color,
        on,
        others_colorless,
    } = rule
    {
        let valid_scope = matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        ) && matches!(
            lowering.zones.as_deref(),
            None | Some([crate::AbilityZone::Battlefield])
        );
        if valid_scope
            && matches!(on, ir::ManaPayment::Anything)
            && !others_colorless
            && let Some(allowed) = as_color
            && let (Some(actual), Some(allowed)) = (
                vocabulary::fixed_color(color),
                vocabulary::fixed_color(allowed),
            )
        {
            return Ok(crate::compiler_static::static_mana_spend_as_program(
                mana_kind(actual),
                mana_kind(allowed),
            ));
        }
    }
    Err(lowering.refuse(
        "PlayerRule",
        rule,
        NodeCapability::Engine("no payment reads this mana spending permission"),
    ))
}

/// A limit on the spells that a player casts in a turn, on the battlefield.
/// Another rule gives `None`.
fn cast_limit(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    rule: &ir::PlayerRule,
) -> Option<Lowered<Program>> {
    let ir::PlayerRule::LimitPerTurn { action, amount } = rule else {
        return None;
    };
    if !matches!(
        lowering.zones.as_deref(),
        None | Some([crate::AbilityZone::Battlefield])
    ) {
        return None;
    }
    // A limit of every spell beside other rules of its sentence counts the
    // casts of the turn, to any number. A rule that stands alone takes this
    // program before it comes here.
    if matches!(amount, ir::Expr::Constant(2..))
        && let Some(program) =
            super::player_rule::spell_limit(players, &[ir::Change::PlayerRule(rule.clone())])
    {
        return Some(Ok(program));
    }
    if let (ir::PlayerAction::CastSpell { from: None, filter }, ir::Expr::Constant(1)) =
        (action, amount)
    {
        return Some(prohibition::one_spell_a_turn(
            lowering, players, rule, filter,
        ));
    }
    None
}

/// Fixed increases share a positive u32 operand but differ in whose total
/// they affect and where the source ability can operate.
fn fixed_player_increase(
    players: &ir::PlayerSet,
    rule: &ir::PlayerRule,
    battlefield: bool,
) -> Option<(RestrictionKind, i64)> {
    let controller = matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    );
    let (kind, amount) = if let ir::PlayerRule::AdditionalLandPlays(
        // A land play is a permission, so "up to" adds the same allowance.
        ir::Count::Exactly(ir::Expr::Constant(amount))
        | ir::Count::UpTo(ir::Expr::Constant(amount)),
    ) = rule
    {
        let kind = if matches!(players, ir::PlayerSet::All) {
            RestrictionKind::EachPlayerAdditionalLandPlays
        } else if controller {
            RestrictionKind::AdditionalLandPlays
        } else {
            return None;
        };
        (kind, *amount)
    } else if let ir::PlayerRule::DevotionBonus(ir::Expr::Constant(amount)) = rule
        && controller
        && battlefield
    {
        (RestrictionKind::ControllerDevotionBonus, *amount)
    } else {
        return None;
    };
    (amount > 0 && u32::try_from(amount).is_ok()).then_some((kind, amount))
}

/// Player restrictions carry their scope in the emitted restriction kind.
/// Validate the affected players before emitting that program.
pub(super) fn player_static(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    rule: &ir::PlayerRule,
) -> Lowered<Program> {
    if let Some(program) = super::own_ability_mana::rule(lowering, players, rule) {
        return Ok(program);
    }
    if let ir::PlayerRule::RevealDraws {
        first_during: Some(turns),
        optional,
    } = rule
    {
        return super::player_rule::reveal_first_draw(lowering, players, rule, turns, *optional);
    }
    if matches!(rule, ir::PlayerRule::SpendColorAs { .. }) {
        return spend_color_as(lowering, players, rule);
    }
    if matches!(rule, ir::PlayerRule::SpendManaAs { .. }) {
        return spend_any::lower(lowering, players, rule);
    }
    if let ir::PlayerRule::ActivationCost {
        abilities,
        change,
        floor,
    } = rule
    {
        return super::player_rule::activation_cost(lowering, players, abilities, change, *floor);
    }
    if let ir::PlayerRule::SpellCost { spells, modifier } = rule {
        return spell_cost(lowering, players, spells, modifier);
    }
    if let Some(program) = cast_limit(lowering, players, rule) {
        return program;
    }
    if let ir::PlayerRule::ActivationGrant { abilities, grant } = rule {
        return activation_allowance::lower(lowering, players, rule, abilities, grant);
    }
    let controller = matches!(
        players,
        ir::PlayerSet::One(ir::PlayerRef::AbilityController)
    );
    let everyone = matches!(players, ir::PlayerSet::All);
    let mut emitter = Emitter::default();
    let mut restrict = |kind: RestrictionKind, inputs: &[Operand]| {
        let inputs = inputs
            .iter()
            .map(|input| match input {
                Operand::Int(value) => emitter.constant(*value),
                Operand::Bool(value) => {
                    let out = emitter.register(ValueType::Bool);
                    emitter.push(Operation::ConstBool { out, value: *value });
                    out
                }
            })
            .collect();
        emitter.push(Operation::EmitRestriction { kind, inputs });
    };
    let battlefield = matches!(
        lowering.zones.as_deref(),
        None | Some([crate::AbilityZone::Battlefield])
    );
    if let ir::PlayerRule::GrantKeyword(ir::PlayerKeyword::Protection(protection)) = rule
        && controller
        && battlefield
    {
        return player_protection::program(lowering, protection);
    }
    if let ir::PlayerRule::HandSize(hand_size) = rule {
        return hand_size_rule(lowering, players, rule, hand_size, battlefield);
    }
    if let Some(program) = keyword_cast_cost::lower(players, rule)
        && battlefield
    {
        return Ok(program);
    }
    if let Some(program) = super::activation_scope::keyword_cost(lowering, players, rule) {
        return program;
    }
    if battlefield && let Some(program) = fixed_restriction(players, rule) {
        return Ok(program);
    }
    // "Players can activate abilities only during their own turns".
    if matches!(
        rule,
        ir::PlayerRule::ActivationTiming(ir::SpellTiming::OwnTurnOnly)
    ) && battlefield
        && matches!(players, ir::PlayerSet::All)
    {
        return Ok(prohibition::activation_outside_own_turn());
    }
    if let ir::PlayerRule::SpellTiming { spells, timing } = rule
        && battlefield
    {
        return spell_timing::lower(lowering, players, rule, spells, timing);
    }
    if let ir::PlayerRule::SpellsHaveAbilities {
        spells,
        from,
        nth_each_turn,
        abilities,
    } = rule
        && battlefield
    {
        return spell_abilities::lower(
            lowering,
            players,
            rule,
            spells,
            from.as_ref(),
            nth_each_turn.as_ref(),
            abilities,
        );
    }
    if matches!(rule, ir::PlayerRule::LifeTotalLocked)
        && battlefield
        && let Some(program) = prohibition::life_total_lock(players)
    {
        return Ok(program);
    }
    if let ir::PlayerRule::Prohibit(action) = rule
        && battlefield
        && let Some(program) = cast_ban::program(lowering, players, rule, action)?
    {
        return Ok(program);
    }
    if let ir::PlayerRule::Prohibit(action) = rule
        && battlefield
        && let Some(program) = prohibition::player_act(lowering, players, rule, action)?
    {
        return Ok(program);
    }
    if let ir::PlayerRule::CantBeCaused { action, by } = rule
        && battlefield
        && let Some(program) = prohibition::opponent_cause(players, action, by)
    {
        return Ok(program);
    }
    if let ir::PlayerRule::DamageLifeFloor(ir::Expr::Constant(minimum @ 1..)) = rule
        && controller
    {
        return crate::compiler_static_damage::program(
            &crate::StaticDamageSource::Any,
            crate::StaticDamageRecipient::Controller,
            crate::StaticDamageCondition::Always,
            crate::StaticDamageOutcome::ControllerLifeFloor { minimum: *minimum },
        )
        .ok_or_else(|| {
            lowering.refuse(
                "PlayerRule",
                rule,
                NodeCapability::Engine("no life floor of this player set or value"),
            )
        });
    }
    if matches!(
        rule,
        ir::PlayerRule::TargetsMustInclude(ir::ObjectFilter::Subtype(SubType::Flagbearer))
    ) && matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    ) {
        restrict(RestrictionKind::OpponentsMustChooseFlagbearer, &[]);
    } else if matches!(
        rule,
        ir::PlayerRule::AdditionalLandPlays(ir::Count::AnyNumber)
    ) && controller
    {
        restrict(RestrictionKind::UnlimitedLandPlays, &[]);
    } else if let Some((kind, amount)) = fixed_player_increase(players, rule, battlefield) {
        restrict(kind, &[Operand::Int(amount)]);
    } else if let ir::PlayerRule::Skip(ir::TurnSection::Draw) = rule
        && controller
    {
        restrict(
            RestrictionKind::OptionalSkipDrawDuringDrawStep,
            &[Operand::Bool(true)],
        );
    } else if let ir::PlayerRule::DamageDoesNotCauseLifeLoss = rule
        && controller
    {
        restrict(RestrictionKind::ControllerDamageKeepsLife, &[]);
    } else if matches!(
        rule,
        ir::PlayerRule::Unique(ir::UniquePlayerRule::RadiationGainsLife)
    ) && controller
    {
        restrict(RestrictionKind::ControllerGainsLifeFromRadiation, &[]);
    } else if ignores_hexproof_of_opponents(players, rule) {
        restrict(RestrictionKind::ControllerIgnoresOpponentsHexproof, &[]);
    } else if let Some((kind, operands)) = player_keeps::rule(rule, controller, everyone) {
        let operands = operands.into_iter().map(Operand::Int);
        restrict(kind, &operands.collect::<Vec<_>>());
    } else if let ir::PlayerRule::Prohibit(ir::PlayerAction::LoseGame {
        reason: Some(ir::GameLossReason::NonpositiveLife),
    }) = rule
        && controller
        && battlefield
    {
        restrict(RestrictionKind::CantLoseForLifeTotal, &[]);
    } else if let ir::PlayerRule::Prohibit(ir::PlayerAction::GainLife) = rule
        && everyone
    {
        restrict(RestrictionKind::PlayersCantGainLife, &[]);
    } else if let Some([class, activations]) = super::activation_scope::keyword_offer(players, rule)
        && battlefield
    {
        restrict(
            RestrictionKind::KeywordCostOffer,
            &[Operand::Int(class), Operand::Int(activations)],
        );
    } else {
        let gap = if let ir::PlayerRule::KeywordCost {
            keyword, change, ..
        } = rule
        {
            NodeCapability::Engine(player_gap::keyword_cost(*keyword, change))
        } else {
            NodeCapability::Engine(player_gap::gap(rule))
        };
        return Err(lowering.refuse("PlayerRule", rule, gap));
    }
    Ok(emitter.finish(ProgramKind::ContinuousContribution))
}

/// "Your opponents can be the targets of spells and abilities you control as
/// though they didn't have hexproof". The rule is one of the player who
/// targets (rule 702.11b).
fn ignores_hexproof_of_opponents(players: &ir::PlayerSet, rule: &ir::PlayerRule) -> bool {
    matches!(
        rule,
        ir::PlayerRule::TargetableDespite {
            sources: ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(
                ir::PlayerRef::AbilityController
            )),
            keyword: ir::TargetingKeyword::Hexproof,
        }
    ) && matches!(
        players,
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
    )
}

/// The implicit origin is each attacking player. The domain must name
/// opponents and include their planeswalkers (508.1b-c).
pub(super) fn directional_attack(players: &ir::PlayerSet, rule: &ir::PlayerRule) -> bool {
    let ir::PlayerRule::AttackOnly(ir::AttackDefenders::PlayersAndPlaneswalkers(
        ir::PlayerSet::One(ir::PlayerRef::InChosenDirection {
            from: None,
            among: Some(among),
        }),
    )) = rule
    else {
        return false;
    };
    matches!(players, ir::PlayerSet::All)
        && matches!(
            among.as_ref(),
            ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
        )
}

/// A rule of a source on the battlefield that one restriction with constant
/// operands states completely.
fn fixed_restriction(players: &ir::PlayerSet, rule: &ir::PlayerRule) -> Option<Program> {
    let everyone = matches!(players, ir::PlayerSet::All);
    let (operands, kind) = if let ir::PlayerRule::KeywordCost {
        keyword: ir::CostedKeyword::Morph,
        cards: ir::ObjectFilter::Any,
        change: ir::KeywordCostChange::Increase(amount),
        per: None,
        first_each_turn: false,
    } = rule
        && everyone
    {
        let amount = vocabulary::generic_mana_operand(amount).filter(|amount| *amount > 0)?;
        (vec![i64::from(amount)], RestrictionKind::MorphCostIncrease)
    } else if let ir::PlayerRule::Prohibit(ir::PlayerAction::CastSpell {
        filter:
            ir::ObjectFilter::Property {
                property: ir::Property::ManaValue,
                test:
                    ir::NumberTest::Compare {
                        comparison: ir::Comparison::LessOrEqual,
                        value: ir::Expr::Constant(bound),
                    },
            },
        from: None,
    }) = rule
        && matches!(
            players,
            ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController)
        )
    {
        let bound = u32::try_from(*bound).ok()?;
        (
            vec![i64::from(bound)],
            RestrictionKind::OpponentsCantCastSpellsWithManaValueAtMost,
        )
    } else if matches!(
        rule,
        ir::PlayerRule::Decides(ir::GameDecision::HowCreaturesBlock(
            ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature),
        ))
    ) && matches!(players, ir::PlayerSet::One(ir::PlayerRef::AttackingPlayer))
    {
        (vec![], RestrictionKind::AttackingPlayerChoosesBlocks)
    } else if directional_attack(players, rule) {
        (vec![], RestrictionKind::AttackInChosenDirection)
    } else if defender_assigns(players, rule) {
        (vec![], RestrictionKind::DefenderAssignsAttackersDamage)
    } else if matches!(rule, ir::PlayerRule::Skip(ir::TurnSection::Untap)) && everyone {
        (vec![], RestrictionKind::PlayersSkipUntapSteps)
    } else {
        return None;
    };
    Some(crate::compiler_effects::constant_restriction_program(
        operands, kind,
    ))
}

/// "Rather than the attacking player, you assign the combat damage of each
/// creature attacking you" (rule 510.1c).
fn defender_assigns(players: &ir::PlayerSet, rule: &ir::PlayerRule) -> bool {
    let ir::PlayerRule::Decides(ir::GameDecision::CombatDamageOf(ir::ObjectFilter::AllOf(members))) =
        rule
    else {
        return false;
    };
    let [
        ir::ObjectFilter::CardType(oracle_ir_grammar::model::mtg_types::CardType::Creature),
        ir::ObjectFilter::AttackingDefender(defenders),
    ] = members.as_slice()
    else {
        return false;
    };
    matches!(
        (players, defenders.as_ref()),
        (
            ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            ir::AttackDefenders::Players(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
        )
    )
}

/// A rule of the maximum hand size, which only a permanent states here.
fn hand_size_rule(
    lowering: &mut Lowering,
    players: &ir::PlayerSet,
    rule: &ir::PlayerRule,
    hand_size: &ir::HandSizeRule,
    battlefield: bool,
) -> Lowered<Program> {
    let gap = if battlefield {
        if let Some(program) = hand_size_program(lowering, players, hand_size) {
            return Ok(program);
        }
        "no maximum hand size for this player or value"
    } else {
        "no player rule of a source outside the battlefield"
    };
    Err(lowering.refuse("PlayerRule", rule, NodeCapability::Engine(gap)))
}

fn hand_size_program(
    lowering: &Lowering,
    players: &ir::PlayerSet,
    rule: &ir::HandSizeRule,
) -> Option<Program> {
    use crate::{MaximumHandSize, StaticPlayerReference};
    let player = match players {
        ir::PlayerSet::One(ir::PlayerRef::AbilityController) => {
            StaticPlayerReference::SourceController
        }
        ir::PlayerSet::One(ir::PlayerRef::Chosen)
            if lowering.single_entry_value() == Some(crate::EntryValueKind::Opponent) =>
        {
            StaticPlayerReference::ChosenPlayer
        }
        ir::PlayerSet::OpponentsOf(ir::PlayerRef::AbilityController) => {
            StaticPlayerReference::Opponents
        }
        ir::PlayerSet::All => StaticPlayerReference::EachPlayer,
        ir::PlayerSet::DamageRecipients
        | ir::PlayerSet::Intersection(_)
        | ir::PlayerSet::Matching { .. }
        | ir::PlayerSet::AtAnnouncement(_)
        | ir::PlayerSet::Union(_)
        | ir::PlayerSet::One(_)
        | ir::PlayerSet::OpponentsOf(_)
        | ir::PlayerSet::OthersThan(_)
        | ir::PlayerSet::Targets(_)
        | ir::PlayerSet::DamagedBy(_)
        | ir::PlayerSet::Scoped
        | ir::PlayerSet::OpponentsAttackedBy { .. }
        | ir::PlayerSet::GainedLifeBy(_)
        | ir::PlayerSet::PlaneAffiliation { .. }
        | ir::PlayerSet::SuggestedIn(_)
        | ir::PlayerSet::RelatedPlaneAffiliation { .. } => return None,
    };
    let maximum = match rule {
        ir::HandSizeRule::Unlimited => MaximumHandSize::Unlimited,
        ir::HandSizeRule::Set(ir::Expr::Constant(value)) => {
            MaximumHandSize::Fixed(u16::try_from(*value).ok()?)
        }
        ir::HandSizeRule::Adjust(ir::Expr::Constant(value)) => {
            MaximumHandSize::Adjust(i32::try_from(*value).ok()?)
        }
        ir::HandSizeRule::Set(value) => super::hand_size_rule::computed(value)?,
        ir::HandSizeRule::Adjust(..) => return None,
    };
    Some(crate::compiler_effects::constant_restriction_program(
        vec![player.runtime_tag(), maximum.runtime_value()],
        RestrictionKind::MaximumHandSize,
    ))
}

/// A constant a restriction reads.
enum Operand {
    Int(i64),
    Bool(bool),
}

#[cfg(test)]
mod devotion_tests;

#[cfg(test)]
#[path = "rule_change_block_capacity_tests.rs"]
mod block_capacity_tests;

#[cfg(test)]
#[path = "rule_change_temp_attack_tests.rs"]
mod temp_attack_tests;

#[cfg(test)]
#[path = "rule_change_attack_exception_tests.rs"]
mod attack_exception_tests;

#[cfg(test)]
#[path = "rule_change_combat_damage_tests.rs"]
mod combat_damage_tests;

#[cfg(test)]
#[path = "rule_change_spell_cost_tests.rs"]
mod spell_cost_tests;

#[cfg(test)]
#[path = "rule_change_attached_tests.rs"]
mod attached_tests;

#[cfg(test)]
#[path = "rule_change_require_combat_tests.rs"]
mod require_combat_tests;

#[cfg(test)]
#[path = "rule_change_blocker_minimum_tests.rs"]
mod blocker_minimum_tests;
