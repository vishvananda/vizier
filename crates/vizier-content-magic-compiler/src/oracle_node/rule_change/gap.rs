//! The engine part that a refused rule change lacks. Each name says what no
//! reader of the engine does, not how the card prints the rule.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::oracle_node::context::NodeCapability;

/// A static or timed requirement that `require` does not lower.
pub(super) fn requirement(action: &ir::ObjectAction) -> NodeCapability {
    NodeCapability::Engine(match action {
        // `attack_requirements::satisfied` scores a defending player only.
        ir::ObjectAction::Attack(..) => "attack requirement toward these defenders",
        // `forced_blocking` requires blocks by all able creatures, by all
        // with flying, or by one creature of any kind.
        ir::ObjectAction::BeBlocked(..) => "block requirement by described creatures",
        ir::ObjectAction::Block(..) => "requirement to block described attackers",
        ir::ObjectAction::Counter
        | ir::ObjectAction::Copy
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
        | ir::ObjectAction::BePlayed => "requirement of this act",
    })
}

/// A cost to attack or block that does not lower. The engine charges fixed
/// generic mana that the object's own restrictions state, and lands.
pub(super) fn cost(action: &ir::ObjectAction, parts: &[ir::CostPart]) -> NodeCapability {
    let other_mana = matches!(parts, [ir::CostPart::Mana(mana)]
        if mana.iter().any(|symbol| !matches!(symbol, ir::ManaSymbol::Generic(_))));
    let fixed = if other_mana {
        "combat cost in other than generic mana"
    } else {
        "counted, nonmana or described combat cost"
    };
    NodeCapability::Engine(match action {
        ir::ObjectAction::Attack(..)
        | ir::ObjectAction::Block(..)
        | ir::ObjectAction::Counter
        | ir::ObjectAction::Copy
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
        | ir::ObjectAction::BePlayed => fixed,
        // `block_controller_mana_cost` reads the blocker's restrictions.
        ir::ObjectAction::BeBlocked(..) => "block cost that the attacker imposes",
    })
}

/// A limit on a combat declaration that does not lower.
pub(super) fn group(role: &ir::CombatRole, participants: &ir::ObjectFilter) -> NodeCapability {
    let described = !matches!(
        participants,
        ir::ObjectFilter::Any | ir::ObjectFilter::CardType(CardType::Creature)
    );
    NodeCapability::Engine(match role {
        // `combat_blocker_count` states a minimum of two or three and a
        // maximum of one.
        ir::CombatRole::BlockedAttacker => "blocker count limit of this number",
        ir::CombatRole::Attacker | ir::CombatRole::Blocker if described => {
            "companion requirement over described creatures"
        }
        // No declaration reads a limit on the number of attackers or blockers.
        ir::CombatRole::Attacker | ir::CombatRole::Blocker => "limit on a combat declaration",
    })
}

/// A static prohibition that no `ProhibitedAct` and no restriction states.
pub(super) fn prohibition(action: &ir::ObjectAction) -> NodeCapability {
    NodeCapability::Engine(match action {
        ir::ObjectAction::Untap => "prohibition on becoming untapped",
        ir::ObjectAction::ReceiveCounters(..) => "prohibition on placing counters",
        ir::ObjectAction::LoseCounters(..) => "prohibition on removing counters",
        ir::ObjectAction::Transform => "transform prohibition",
        ir::ObjectAction::TurnFaceUp => "turn face up prohibition",
        ir::ObjectAction::PhaseOut => "phase-out prohibition",
        ir::ObjectAction::PhaseIn => "phase-in prohibition",
        ir::ObjectAction::Sacrifice => "sacrifice prohibition",
        ir::ObjectAction::Regenerate => "regeneration prohibition",
        ir::ObjectAction::Copy => "copy prohibition",
        ir::ObjectAction::Cast => "prohibition on casting the affected object",
        ir::ObjectAction::BePlayed => "prohibition on playing the affected object",
        ir::ObjectAction::BeAttacked => "attack prohibition on the affected object",
        ir::ObjectAction::ChangeControl => "control change prohibition",
        ir::ObjectAction::BecomeSuspected => "suspect prohibition",
        ir::ObjectAction::BeBeamedUp => "beam up prohibition",
        // `rule` lowers each of these acts for some operands.
        ir::ObjectAction::Counter
        | ir::ObjectAction::Activate(..)
        | ir::ObjectAction::BeTargeted(..)
        | ir::ObjectAction::Crew
        | ir::ObjectAction::BeAttachedBy { .. }
        | ir::ObjectAction::Attack(..)
        | ir::ObjectAction::Block(..)
        | ir::ObjectAction::BeBlocked(..) => "prohibition over these operands",
    })
}

/// A rule change that `lower` reads for no operand, or not for these. A rule
/// with no verified engine part is left to its lowering owner.
pub(super) fn missing(rule: &ir::RuleChange) -> NodeCapability {
    let part = match rule {
        // `combat_blocker_count` and the declarations take fixed numbers.
        ir::RuleChange::CombatGroup { .. } => "counted combat group limit",
        // `block_cost_payer` takes the controller of the blocker.
        ir::RuleChange::CombatCost { .. } => "combat cost paid by another player",
        // `attack_eligibility` excepts defender and haste only.
        ir::RuleChange::AttackException { .. } => "attack exception of this kind",
        // `can_block` refuses every tapped creature.
        ir::RuleChange::BlockWhileTapped => "block by a tapped creature",
        ir::RuleChange::BlockCapacity(..) => "counted block capacity",
        ir::RuleChange::CombatDamage(ir::CombatDamageRule::AsUnblocked { optional: false }) => {
            "mandatory combat damage assignment as though unblocked"
        }
        ir::RuleChange::CombatDamage(..) | ir::RuleChange::AssignDamageTo { .. } => {
            "combat damage assignment of this kind"
        }
        // `static_combat_requirements` takes the source's controller.
        ir::RuleChange::GoadedBy(..) => "goad by a player other than the source's controller",
        // Only a static ability states the exemption for its objects.
        ir::RuleChange::LegendRuleExempt => "legend rule exemption",
        ir::RuleChange::TapPowerBonus { .. } => "counted tap power bonus",
        // `additional_cost_crew` adds a fixed bonus to power only.
        ir::RuleChange::TapPowerMultiplier { .. } | ir::RuleChange::TapCostUsesToughness(..) => {
            "tap cost paid with another value than power plus a bonus"
        }
        // A linked "when you do" lowers only as the printed static ability of
        // the source (`frame::exert_on_attack`).
        ir::RuleChange::MayExert(..) => "linked exert ability that another object grants",
        // `lower` reads the static form of these.
        ir::RuleChange::BlockedAsThoughLacking(..) | ir::RuleChange::BlocksDespite { .. } => {
            "block permission as though without an evasion"
        }
        // `block_oracle::can_block` reads no fact of the defending player.
        ir::RuleChange::BlockedByDefender { .. } | ir::RuleChange::BlocksOnlyIf(..) => {
            "block restriction by a fact of a player"
        }
        ir::RuleChange::CantGainAbility(..) => "prohibition on gaining a keyword",
        // `MagicEngine::granted_activation_limit` counts grants only.
        ir::RuleChange::ActivationsEachTurn { .. } => {
            "per-turn activation limit that a static rule raises"
        }
        // `StaticActivatedAbilityTargetRelation` tells the source apart
        // from any other target, and nothing else.
        ir::RuleChange::OwnActivationCost { .. } => {
            "activation cost change by a property of the target"
        }
        // The one control restriction names every other player.
        ir::RuleChange::CantGainControl(..) => "control restriction for a named set of players",
        // No reader takes a rule by its name.
        ir::RuleChange::Primitive { .. } => "rule form that is known by its name only",
        // Only a static ability states the exemption for its objects.
        ir::RuleChange::DamageStaysMarked => "exemption from cleanup damage removal",
        ir::RuleChange::TargetableDespite { .. } => {
            "targeting permission despite hexproof or shroud"
        }
        // `can_attach_equipment` reads protection and card types only.
        ir::RuleChange::AttachOnlyTo(..) => "attach restriction over described permanents",
        // `attack_requirements::satisfied` reads no other declaration.
        ir::RuleChange::AttackDrags(..) | ir::RuleChange::AttacksWhenAttacking(..) => {
            "attack requirement that another attacker creates"
        }
        ir::RuleChange::CounterLimit { .. } => "limit on counters",
        ir::RuleChange::Unique(rule) => unique(*rule),
        ir::RuleChange::Prohibit(..)
        | ir::RuleChange::RequireCombat { .. }
        | ir::RuleChange::UntapStep { .. }
        | ir::RuleChange::CantAttackDefenderIf(..) => return NodeCapability::Lowering,
    };
    NodeCapability::Engine(part)
}

/// What the engine lacks to keep this rule for a duration. Each name is for
/// a rule that no resolving effect can keep.
pub(super) fn timed(rule: &ir::RuleChange) -> NodeCapability {
    let part = match rule {
        ir::RuleChange::Prohibit(action) => prohibition_gap(action),
        // A live rule keeps one attacker by identity (`BlocksCapturedIfAble`),
        // and a directed attack captures a player only.
        ir::RuleChange::RequireCombat { action, amount: _ } => match action {
            ir::ObjectAction::Attack(..) => {
                "attack requirement with these defenders for a duration"
            }
            ir::ObjectAction::Block(..) => "block requirement with these attackers for a duration",
            ir::ObjectAction::BeBlocked(..) => {
                "requirement to be blocked by these creatures for a duration"
            }
            ir::ObjectAction::Counter
            | ir::ObjectAction::Copy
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
            | ir::ObjectAction::BePlayed => "this combat requirement for a duration",
        },
        // `combat_attack_payment::attacker_has_cost` reads costs from static
        // contributions only.
        ir::RuleChange::CombatCost { .. } => "combat cost that a resolved effect creates",
        ir::RuleChange::GoadedBy(..) => "goad by a player that the effect names",
        // Only a static ability states the exemption for its objects.
        ir::RuleChange::LegendRuleExempt => "legend rule exemption",
        ir::RuleChange::CantGainAbility(..) => "prohibition on gaining a keyword",
        ir::RuleChange::TargetableDespite { .. } => {
            "targeting permission despite hexproof or shroud"
        }
        // `damage_as_unblocked` offers the assignment as a choice only.
        ir::RuleChange::CombatDamage(ir::CombatDamageRule::AsUnblocked { optional: false }) => {
            "mandatory combat damage assignment as though unblocked"
        }
        ir::RuleChange::CombatDamage(..)
        | ir::RuleChange::BlockCapacity(..)
        | ir::RuleChange::CombatGroup { .. }
        | ir::RuleChange::Unique(..)
        | ir::RuleChange::Primitive { .. }
        | ir::RuleChange::UntapStep { .. }
        | ir::RuleChange::AttackException { .. }
        | ir::RuleChange::BlockWhileTapped
        | ir::RuleChange::TapPowerBonus { .. }
        | ir::RuleChange::MayExert(..)
        | ir::RuleChange::BlockedAsThoughLacking(..)
        | ir::RuleChange::DamageStaysMarked
        | ir::RuleChange::AttachOnlyTo(..)
        | ir::RuleChange::BlocksOnlyIf(..)
        | ir::RuleChange::BlockedByDefender { .. }
        | ir::RuleChange::AttackDrags(..)
        | ir::RuleChange::AttacksWhenAttacking(..)
        | ir::RuleChange::BlocksDespite { .. }
        | ir::RuleChange::TapCostUsesToughness(..)
        | ir::RuleChange::CounterLimit { .. }
        | ir::RuleChange::ActivationsEachTurn { .. }
        | ir::RuleChange::OwnActivationCost { .. }
        | ir::RuleChange::AssignDamageTo { .. }
        | ir::RuleChange::TapPowerMultiplier { .. }
        | ir::RuleChange::CantAttackDefenderIf(..)
        | ir::RuleChange::CantGainControl(..) => "this rule change for a duration",
    };
    NodeCapability::Engine(part)
}

fn prohibition_gap(action: &ir::ObjectAction) -> &'static str {
    match action {
        ir::ObjectAction::Untap => "prohibition on becoming untapped",
        ir::ObjectAction::PhaseOut => "phase-out prohibition",
        ir::ObjectAction::BeTargeted(..) => "targeting restriction for a duration",
        ir::ObjectAction::Counter => "counter prohibition for a duration",
        ir::ObjectAction::Attack(..) => "attack restriction toward these defenders for a duration",
        ir::ObjectAction::Block(..) => "block restriction over these attackers for a duration",
        ir::ObjectAction::BeBlocked(..) => "evasion from these blockers for a duration",
        ir::ObjectAction::Activate(..) => "activation prohibition of this class for a duration",
        ir::ObjectAction::Copy
        | ir::ObjectAction::Regenerate
        | ir::ObjectAction::Sacrifice
        | ir::ObjectAction::ReceiveCounters(..)
        | ir::ObjectAction::Transform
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
        | ir::ObjectAction::BePlayed => "this prohibition for a duration",
    }
}

/// The engine part of a rule that one card prints. No restriction states any
/// of them.
fn unique(rule: ir::UniqueObjectRule) -> &'static str {
    use ir::UniqueObjectRule as U;
    match rule {
        U::ColorlessSourceOfDamage => "damage source that counts as colorless",
        U::TapsOnlyToAttack => "permanent that only an attack can tap",
        U::BlockedOnlyByAll => "block only by every creature of the defending player",
        U::BlockedByExactlyOne => "requirement of exactly one blocker",
        U::DestroyedOnlyBySingleSource => "lethal damage counted for each source",
        U::SurvivesZeroLoyalty => "planeswalker that stays with zero loyalty",
        U::DamageToItUnpreventable => "unpreventable damage to one permanent",
        U::LethalDamageUsesPower => "lethal damage measured by power",
        U::AssignsAsThoughPowerPositive => "combat damage of a negative power",
        U::CountersFollowBetweenZones => "counters that follow a card between zones",
        U::CastWhileSearched => "casting a card while its library is searched",
    }
}
