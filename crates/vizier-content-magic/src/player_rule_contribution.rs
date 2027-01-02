//! The contribution of a player rule that a resolving spell or ability
//! creates (rules 608.2c, 611.2a and 611.2c). The program is the static rule
//! itself, read for one player whom the effect fixes as it is created: "you"
//! and "your opponents" in the rule are relative to that player. Its one
//! capture names the player and keeps the contribution with its own creation.
//!
//! The builder and the decoder are one pair, so the compiler can create only
//! a rule that the engine reads for a fixed player.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{
    CaptureKind, CaptureSpec, CountChange, ObjectPredicate, Operation, Program, ProgramKind,
    ProhibitedAct, Register, ValueType,
};

use crate::static_play_permission::lasts_without_a_source;
use crate::{
    StaticDamageCondition, StaticDamageOutcome, StaticDamageRecipient, StaticDamageSource,
    StaticLandPlayPermission, StaticLibraryTopPermission, StaticRestriction,
    decode_static_land_play_permission, decode_static_library_top_permission,
    decode_static_play_permissions, decode_static_restriction, has_static_play_permission,
};

/// Resolution operand holding a public direction choice.
pub const DIRECTION_CAPTURE: CaptureSpec = CaptureSpec {
    tag: vizier_rules::CHOSEN_DIRECTION_CAPTURE,
    kind: CaptureKind::ChosenValue,
    value_type: ValueType::Int,
};

/// Directions are numbered in printed order, independently of seat ids.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeatDirection {
    Left,
    Right,
}

impl SeatDirection {
    #[must_use]
    pub const fn from_option(option: i64) -> Option<Self> {
        match option {
            0 => Some(Self::Left),
            1 => Some(Self::Right),
            _ => None,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Left => "Left",
            Self::Right => "Right",
        }
    }
}

/// A rule about players that a resolution fixes for some of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayerRuleContribution {
    /// A rule that the reader of live restrictions returns.
    Restriction(StaticRestriction),
    /// A prohibition about the card name that the resolution chose and keeps
    /// under this capture tag (rule 201.4). The engine states the name in the
    /// predicate of the prohibition.
    NamedProhibition(u16, StaticRestriction),
    /// Protection of the player from the color that the resolution chose and
    /// keeps under this capture tag (rules 608.2d and 702.16a). The engine
    /// states the color as the quality.
    ChosenColorProtection(u16),
    /// The second capture fixes a direction, never a particular defender.
    AttackDirection(u16),
    /// More land plays in each of the player's turns (rule 305.2).
    LandPlays(StaticLandPlayPermission),
    /// A permission to play cards of the player's graveyard, which the reader
    /// of play permissions returns (rule 601.3).
    Play,
    /// An alternative cost of the player's spells (rule 118.9), which the
    /// reader of offered costs returns.
    CostOffer,
    /// The player may look at the top card of their library (rule 401.5),
    /// which the reader of library permissions asks for.
    LibraryLook,
}

/// Whether the engine answers this restriction for a fixed player. Such a
/// rule reads nothing of the permanent that states it.
fn read_for_a_fixed_player(restriction: &StaticRestriction) -> bool {
    if let StaticRestriction::Prohibition { act, .. } = restriction {
        return match act {
            ProhibitedAct::CastSpell(_)
            | ProhibitedAct::CastSpellOutsideSorceryTiming(_)
            | ProhibitedAct::CastSpellOutsideOwnTurn(_)
            | ProhibitedAct::Activate(_, Some(_))
            | ProhibitedAct::LiftActivationLimit(..)
            | ProhibitedAct::CastAnotherSpell(_)
            | ProhibitedAct::GainLife(_)
            | ProhibitedAct::LoseLife(_)
            | ProhibitedAct::ChangeLife(_)
            | ProhibitedAct::LoseGame(_)
            | ProhibitedAct::WinGame(_)
            | ProhibitedAct::PlayLand(_)
            | ProhibitedAct::EntersUntapped
            | ProhibitedAct::EntersUntappedUnderOpponent
            | ProhibitedAct::EntersUntappedUnderController
            | ProhibitedAct::EntersTapped
            | ProhibitedAct::EntersTappedUnderOpponent
            | ProhibitedAct::EntersTappedUnderController
            | ProhibitedAct::EntersUncastExiled
            | ProhibitedAct::CountsAsNamed
            | ProhibitedAct::GetCounters(_)
            | ProhibitedAct::GetPoisonCounters(_)
            | ProhibitedAct::Draw(_)
            | ProhibitedAct::SearchLibraries(_)
            | ProhibitedAct::MadeToSacrifice(_)
            | ProhibitedAct::MadeToDiscard(_)
            | ProhibitedAct::PayLifeForSpell(_)
            | ProhibitedAct::PayLifeForAbility(_)
            | ProhibitedAct::PayLifeForNonManaAbility(_)
            | ProhibitedAct::SacrificeForSpell(_)
            | ProhibitedAct::SacrificeForAbility(_) => true,
            ProhibitedAct::BlockAffected
            | ProhibitedAct::Block
            | ProhibitedAct::BlockByAffected
            | ProhibitedAct::DragsAttackers
            | ProhibitedAct::AttackNeedsCompanion
            | ProhibitedAct::BlockNeedsCompanion
            | ProhibitedAct::RequireBlockBy { .. }
            | ProhibitedAct::ByPlayer(_)
            | ProhibitedAct::BeTargeted(_)
            | ProhibitedAct::UntapStep
            | ProhibitedAct::CounterSpell(_)
            | ProhibitedAct::Activate(_, None)
            | ProhibitedAct::Crew
            | ProhibitedAct::Live(..)
            | ProhibitedAct::Tax(..)
            | ProhibitedAct::LegendRule
            | ProhibitedAct::DamageRemoval
            | ProhibitedAct::IgnoredHexproof
            | ProhibitedAct::EvasionOfRecipient(_)
            | ProhibitedAct::EvasionAgainstRecipient(_)
            | ProhibitedAct::UntapInOtherSteps
            | ProhibitedAct::Change(_)
            | ProhibitedAct::PaysWithToughness(_)
            | ProhibitedAct::SpendAsAny(..)
            | ProhibitedAct::RequireTwoBlockers
            | ProhibitedAct::AttackedAtMost(_)
            | ProhibitedAct::DeclaredAtMost(_)
            | ProhibitedAct::ReplaceCount
            | ProhibitedAct::MayExert
            | ProhibitedAct::DemandsAttack { .. }
            | ProhibitedAct::TargetedInGraveyards
            | ProhibitedAct::KeptFromColoredSpells { .. }
            | ProhibitedAct::DamageUnpreventable { .. }
            | ProhibitedAct::ReceiveCounters(_)
            | ProhibitedAct::KeepsCounters(_)
            | ProhibitedAct::HaveKeyword(_)
            | ProhibitedAct::AttachOnlyTo
            | ProhibitedAct::EnterBattlefieldFrom(_) => false,
        };
    }
    // A change of a count that reads its permanent has no reader without it.
    if let StaticRestriction::CountRule(body) = restriction {
        return !body.rule.names_tokens()
            && !matches!(
                body.rule.change,
                CountChange::Computed { .. } | CountChange::KindsOfSource
            );
    }
    matches!(
        restriction,
        // "Damage that would reduce your life total to less than 1."
        StaticRestriction::DamageInterception {
            source: StaticDamageSource::Any,
            recipient: StaticDamageRecipient::Controller,
            condition: StaticDamageCondition::Always,
            outcome: StaticDamageOutcome::ControllerLifeFloor { .. },
        } | StaticRestriction::PlayersCantGainLife
            | StaticRestriction::PlayersCantPlayLands
            | StaticRestriction::ControllerDamageKeepsLife
            | StaticRestriction::ControllerGainsLifeFromRadiation
            | StaticRestriction::ControllerHasHexproof
            | StaticRestriction::PlayersHaveHexproof
            | StaticRestriction::ControllerIgnoresOpponentsHexproof
            | StaticRestriction::ControllerIgnoresOpponentsCreatureHexproof
            | StaticRestriction::ControllerHasShroud
            | StaticRestriction::TapOthersForMana { .. }
            | StaticRestriction::ControllerHasProtection(_)
            | StaticRestriction::GraveyardCardsCantBeTargeted
            | StaticRestriction::KeepsUnspentMana { .. }
            | StaticRestriction::UnspentManaBecomes { .. }
            | StaticRestriction::CantLoseForLifeTotal
            | StaticRestriction::ControllerPlaneswalkersKeepZeroLoyalty
            | StaticRestriction::MaximumHandSize { .. }
            | StaticRestriction::SpellRule { .. }
            | StaticRestriction::SpellLimitPerTurn { .. }
            | StaticRestriction::DrawLimitPerTurn { .. }
            | StaticRestriction::PermanentsEnterTapped
            | StaticRestriction::PermanentTypesEnterTapped { .. }
            | StaticRestriction::OpponentsPermanentTypesEnterTapped { .. }
    )
}

/// The rule that a program without captures states.
fn rule(program: &Program) -> Option<PlayerRuleContribution> {
    if has_static_play_permission(program) {
        return decode_static_play_permissions(program)
            .filter(|rows| lasts_without_a_source(rows))
            .map(|_| PlayerRuleContribution::Play);
    }
    if let Ok(permission) = decode_static_land_play_permission(program) {
        return match permission {
            StaticLandPlayPermission::Additional(_)
            | StaticLandPlayPermission::EachPlayerAdditional(_)
            | StaticLandPlayPermission::Unlimited => {
                Some(PlayerRuleContribution::LandPlays(permission))
            }
            // A zone permission is a different owner's rule.
            StaticLandPlayPermission::FromGraveyard => None,
        };
    }
    // "You may cast spells from your hand without paying their mana costs."
    if crate::decode_spell_cost_offer(program).is_some() {
        return Some(PlayerRuleContribution::CostOffer);
    }
    // "You may look at the top card of your library any time."
    if decode_static_library_top_permission(program) == Ok(StaticLibraryTopPermission::Look) {
        return Some(PlayerRuleContribution::LibraryLook);
    }
    // Only an effect with a fixed player can own a one-use entry
    // replacement. Decode its count program here before the static-only gate.
    let restriction = if program.kind == ProgramKind::ContinuousContribution
        && let Some(count) = crate::static_count_rule::decode(program)
    {
        count
    } else {
        decode_static_restriction(program)
    };
    restriction
        .ok()
        .filter(read_for_a_fixed_player)
        .map(PlayerRuleContribution::Restriction)
}

/// Whether the rule reads nothing of its permanent: its only parameters are
/// players, and a rule names "you" alone, which the effect fixes.
fn names_only_you(program: &Program) -> bool {
    program
        .parameters
        .iter()
        .all(|parameter| parameter.value_type == ValueType::Player)
}

fn player_capture(tag: u16) -> CaptureSpec {
    CaptureSpec {
        tag,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Target,
    }
}

/// The contribution that creates the static rule `program` for the player who
/// is captured under `tag`. `None` is a rule that the engine cannot read for
/// a fixed player, or one that reads its source.
#[must_use]
pub fn player_rule_contribution(program: &Program, tag: u16) -> Option<Program> {
    if !names_only_you(program) || !program.captures.is_empty() {
        return None;
    }
    rule(program)?;
    let mut contribution = program.clone();
    let end = contribution.operations.pop()?;
    // Each parameter and operation defines at most one register, so this
    // index is free.
    let out = Register::new(
        u16::try_from(program.parameters.len() + program.operations.len()).ok()?,
        ValueType::Target,
    );
    contribution.operations.push(Operation::LoadCapture {
        out,
        capture_tag: tag,
    });
    contribution.operations.push(end);
    contribution.captures.push(player_capture(tag));
    Some(contribution)
}

/// The contribution of the prohibition `program`, which describes no object,
/// about the card name captured under `name_tag`: "spells with the chosen
/// name can't be cast". The name is the second capture.
#[must_use]
pub fn named_player_rule_contribution(
    program: &Program,
    tag: u16,
    name_tag: u16,
) -> Option<Program> {
    let mut contribution = player_rule_contribution(program, tag)?;
    let at = contribution.operations.iter().position(|operation| {
        matches!(operation, Operation::EmitProhibition { predicate: None, inputs, .. }
            if inputs.is_empty())
    })?;
    // The loaded player took the index after the program's own registers.
    // The words of a prohibition are subtypes only, so no operation reads the
    // name: its load says that the prohibition is about it.
    let out = Register::new(
        u16::try_from(program.parameters.len() + program.operations.len() + 1).ok()?,
        ValueType::CardName,
    );
    contribution.operations.insert(
        at,
        Operation::LoadCapture {
            out,
            capture_tag: name_tag,
        },
    );
    contribution.captures.push(name_capture(name_tag));
    Some(contribution)
}

fn name_capture(tag: u16) -> CaptureSpec {
    CaptureSpec {
        tag,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::CardName,
    }
}

/// The contribution that gives the player protection from the color captured
/// under `color_tag`. The program that it states is the protection from
/// everything, which the captured color narrows: without the capture it has no
/// reading.
#[must_use]
pub fn chosen_color_protection_contribution(tag: u16, color_tag: u16) -> Option<Program> {
    let program = everything_protection();
    let mut contribution = player_rule_contribution(&program, tag)?;
    let out = Register::new(
        u16::try_from(program.parameters.len() + program.operations.len() + 1).ok()?,
        ValueType::Color,
    );
    contribution.operations.insert(
        0,
        Operation::LoadCapture {
            out,
            capture_tag: color_tag,
        },
    );
    contribution.captures.push(color_capture(color_tag));
    Some(contribution)
}

/// "You have protection from everything" (rule 702.16j).
fn everything_protection() -> Program {
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::new(),
        operations: vec![
            Operation::EmitProtection {
                quality: ObjectPredicate::All(Vec::new()),
                inputs: Vec::new(),
            },
            Operation::EmitRestriction {
                kind: vizier_rules::RestrictionKind::ControllerHasProtection,
                inputs: Vec::new(),
            },
            Operation::Return,
        ],
    }
}

fn color_capture(tag: u16) -> CaptureSpec {
    CaptureSpec {
        tag,
        kind: CaptureKind::ChosenValue,
        value_type: ValueType::Color,
    }
}

/// Whether `program` is a static rule about players that the reader of live
/// restrictions returns for a player whom something fixes, such as an emblem's
/// owner.
#[must_use]
pub fn is_fixed_player_restriction(program: &Program) -> bool {
    if matches!(crate::static_count_rule::decode(program),
        Some(Ok(StaticRestriction::CountRule(body)))
            if body.rule.event == vizier_rules::CountEvent::NextEntry)
    {
        return false;
    }
    let tag = 0;
    matches!(
        player_rule_contribution(program, tag)
            .as_ref()
            .and_then(decode_player_rule_contribution),
        Some((_, PlayerRuleContribution::Restriction(_)))
    )
}

/// A directional attack restriction has two linked inputs. The player
/// anchors the duration. The direction was chosen during this resolution.
#[must_use]
pub fn directional_player_rule_contribution(tag: u16) -> Option<Program> {
    let kind = vizier_rules::RestrictionKind::AttackInChosenDirection;
    (tag != DIRECTION_CAPTURE.tag).then(|| Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: vec![],
        captures: vec![player_capture(tag), DIRECTION_CAPTURE],
        required_capabilities: kind.required_capability().into_iter().collect(),
        operations: vec![
            Operation::LoadCapture {
                out: Register::new(0, ValueType::Int),
                capture_tag: DIRECTION_CAPTURE.tag,
            },
            Operation::EmitRestriction {
                kind,
                inputs: vec![],
            },
            Operation::LoadCapture {
                out: Register::new(1, ValueType::Target),
                capture_tag: tag,
            },
            Operation::Return,
        ],
    })
}

/// The capture tag and the rule of a player rule contribution.
#[must_use]
pub fn decode_player_rule_contribution(program: &Program) -> Option<(u16, PlayerRuleContribution)> {
    if let [player, direction] = program.captures.as_slice()
        && *direction == DIRECTION_CAPTURE
        && directional_player_rule_contribution(player.tag).as_ref() == Some(program)
    {
        return Some((
            player.tag,
            PlayerRuleContribution::AttackDirection(direction.tag),
        ));
    }
    if let [player, name] = program.captures.as_slice()
        && name.value_type == ValueType::CardName
    {
        return decode_named(program, *player, *name);
    }
    if let [player, color] = program.captures.as_slice()
        && color.value_type == ValueType::Color
    {
        return (chosen_color_protection_contribution(player.tag, color.tag).as_ref()
            == Some(program))
        .then_some((
            player.tag,
            PlayerRuleContribution::ChosenColorProtection(color.tag),
        ));
    }
    let [capture] = program.captures.as_slice() else {
        return None;
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !names_only_you(program)
        || *capture != player_capture(capture.tag)
    {
        return None;
    }
    let [
        operations @ ..,
        Operation::LoadCapture { out, capture_tag },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if *capture_tag != capture.tag || out.value_type != ValueType::Target {
        return None;
    }
    let mut stated = program.clone();
    stated.captures.clear();
    stated.operations = operations.to_vec();
    stated.operations.push(Operation::Return);
    Some((capture.tag, rule(&stated)?))
}

/// Take the name out of the program and read the rest as the rule of the
/// player, which then describes every object.
fn decode_named(
    program: &Program,
    player: CaptureSpec,
    name: CaptureSpec,
) -> Option<(u16, PlayerRuleContribution)> {
    if name != name_capture(name.tag) {
        return None;
    }
    let mut stated = program.clone();
    stated.captures = vec![player];
    let at = stated.operations.iter().position(|operation| {
        matches!(operation, Operation::LoadCapture { capture_tag, .. } if *capture_tag == name.tag)
    })?;
    stated.operations.remove(at);
    if !matches!(
        stated.operations.get(at),
        Some(Operation::EmitProhibition {
            predicate: None,
            ..
        })
    ) {
        return None;
    }
    match decode_player_rule_contribution(&stated)? {
        (tag, PlayerRuleContribution::Restriction(restriction)) => Some((
            tag,
            PlayerRuleContribution::NamedProhibition(name.tag, restriction),
        )),
        (
            _,
            PlayerRuleContribution::NamedProhibition(..)
            | PlayerRuleContribution::ChosenColorProtection(_)
            | PlayerRuleContribution::AttackDirection(_)
            | PlayerRuleContribution::LandPlays(_)
            | PlayerRuleContribution::Play
            | PlayerRuleContribution::CostOffer
            | PlayerRuleContribution::LibraryLook,
        ) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vizier_rules::{ProhibitedPlayers, RestrictionKind};

    fn statement(operations: Vec<Operation>) -> Program {
        let mut program = Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: ProgramKind::ContinuousContribution,
            parameters: Vec::new(),
            captures: Vec::new(),
            required_capabilities: std::collections::BTreeSet::new(),
            operations,
        };
        program.operations.push(Operation::Return);
        program
    }

    #[test]
    fn directional_contribution_rejects_an_unbound_or_aliased_answer() {
        let mut program = directional_player_rule_contribution(1).unwrap();
        assert_eq!(
            decode_player_rule_contribution(&program),
            Some((
                1,
                PlayerRuleContribution::AttackDirection(DIRECTION_CAPTURE.tag)
            ))
        );
        assert!(directional_player_rule_contribution(DIRECTION_CAPTURE.tag).is_none());
        assert!(decode_static_restriction(&program).is_err());
        program.captures[1].tag = 8;
        assert!(decode_player_rule_contribution(&program).is_none());
        assert_eq!(SeatDirection::from_option(0), Some(SeatDirection::Left));
        assert_eq!(SeatDirection::from_option(1), Some(SeatDirection::Right));
        assert_eq!(SeatDirection::from_option(2), None);
        assert_eq!(SeatDirection::from_option(-1), None);
        assert_eq!(
            RestrictionKind::from_tag(219),
            Some(RestrictionKind::AttackInChosenDirection)
        );
        assert_eq!(RestrictionKind::from_tag(255), None);
        assert_eq!(
            vizier_rules::ActionKind::from_tag(1311),
            Some(vizier_rules::ActionKind::RecordSourceDirection)
        );
    }

    #[test]
    fn a_prohibition_keeps_its_rule_in_the_contribution() {
        let program = statement(vec![Operation::EmitProhibition {
            act: ProhibitedAct::PlayLand(ProhibitedPlayers::Controller),
            predicate: None,
            inputs: Vec::new(),
        }]);
        let contribution = player_rule_contribution(&program, 0).expect("contribution");
        assert!(matches!(
            decode_player_rule_contribution(&contribution),
            Some((0, PlayerRuleContribution::Restriction(_)))
        ));
        assert!(decode_static_restriction(&contribution).is_err());
        assert!(decode_player_rule_contribution(&program).is_none());
    }

    #[test]
    fn next_entry_needs_a_captured_player_and_an_effect_identity() {
        use vizier_rules::{CountEvent, CountPlayers, CountRule, CounterKind};

        let rule = CountRule {
            event: CountEvent::NextEntry,
            change: CountChange::Plus(2),
            effect_only: false,
            by: CountPlayers::Any,
            players: None,
            permanents: true,
            counter: Some(CounterKind::PlusOnePlusOne.runtime_tag()),
        };
        let mut operations = Vec::new();
        let mut inputs = Vec::new();
        for (index, value) in rule.operands().into_iter().enumerate() {
            let out = Register::new(u16::try_from(index).unwrap(), ValueType::Int);
            operations.push(Operation::ConstInt { out, value });
            inputs.push(out);
        }
        operations.push(Operation::EmitProhibition {
            act: ProhibitedAct::ReplaceCount,
            predicate: None,
            inputs,
        });
        let program = statement(operations);
        assert!(decode_static_restriction(&program).is_err());
        assert!(!is_fixed_player_restriction(&program));
        let mut contribution = player_rule_contribution(&program, 4).unwrap();
        assert!(matches!(
            decode_player_rule_contribution(&contribution),
            Some((4, PlayerRuleContribution::Restriction(StaticRestriction::CountRule(body))))
                if body.rule == rule
        ));
        contribution.captures.clear();
        assert!(decode_player_rule_contribution(&contribution).is_none());
    }

    #[test]
    fn a_rule_about_a_permanent_has_no_contribution() {
        let program = statement(vec![Operation::EmitRestriction {
            kind: RestrictionKind::PlayersSkipUntapSteps,
            inputs: Vec::new(),
        }]);
        assert!(player_rule_contribution(&program, 0).is_none());
    }
}
