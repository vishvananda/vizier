//! A rule of a static ability that holds only under a condition, for the
//! rules that no `Conditional` effect holds (rules 604.1 and 611.3a).
//!
//! The ability keeps its rule and takes the condition as its guard program.
//! A rule enters here only when the engine asks that program where it asks
//! the rule. Every other restriction, permission and cost rule is refused by
//! name.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::gather::Gather as _;
use oracle_ir_grammar::model::ir;
use vizier_content_magic::{
    StaticCostModifier, StaticLandPlayPermission, StaticOperation, StaticRestriction,
    decode_static_cost_modifier, decode_static_land_play_permission,
    decode_static_library_top_permission, decode_static_play_permissions,
    decode_static_restriction,
};
use vizier_rules::{Program, RestrictionKind};

use super::{Guard, TYPE, check_ignore_permission, conditional, declared_program, guard_program};
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::frame::NodeAbility;
use crate::oracle_node::group::{self, GroupKind, NodeGroup, NodePart, PartRole};
use crate::oracle_node::static_ability::{NodeStatic, asks_guard, source_contribution};
use crate::{
    BlockPowerRestriction, BlockProhibition, EffectCondition, EffectSpec, UntapRestrictionSubject,
};

/// The printed abilities under one condition. The rules of one conditioned
/// sentence take the same condition each, so they are guarded in the form that
/// the sentence alone would have.
pub(super) fn sentence_rules(then: Vec<NodeAbility>) -> Vec<NodeAbility> {
    then.into_iter()
        .map(|node| match &node {
            NodeAbility::Group(rules) if matches!(rules.kind, GroupKind::PlayerRules { .. }) => {
                rules.joined_player_rule().unwrap_or(node)
            }
            NodeAbility::Group(_)
            | NodeAbility::Activated(_)
            | NodeAbility::Triggered(_)
            | NodeAbility::Static(_)
            | NodeAbility::Replacement(_)
            | NodeAbility::DeckRule(_)
            | NodeAbility::Prototype
            | NodeAbility::Keyword(_)
            | NodeAbility::Enchant(_)
            | NodeAbility::Spell(_) => node,
        })
        .flat_map(group::printed_abilities)
        .gather()
}

/// A static ability with its condition.
pub(super) enum Guarded {
    /// The condition is part of the ability's change or contribution.
    Change(NodeStatic),
    /// The ability keeps its rule, and the program guards the ability.
    Ability(NodeStatic, Program),
}

impl Guarded {
    pub(super) fn into_ability(self) -> NodeAbility {
        match self {
            Self::Change(node) => NodeAbility::Static(node),
            gated @ Self::Ability(..) => NodeAbility::Group(Box::new(NodeGroup {
                kind: GroupKind::Conditional,
                keyword: "",
                listed: false,
                declaration: None,
                parts: vec![gated.into_part()],
                catalog: None,
            })),
        }
    }

    /// The ability functions in these zones (rule 113.6).
    pub(super) fn scoped(mut self, zones: Vec<crate::AbilityZone>) -> Self {
        let (Self::Change(node) | Self::Ability(node, _)) = &mut self;
        node.zones = Some(zones);
        self
    }

    pub(super) fn into_part(self) -> NodePart {
        let (node, condition) = match self {
            Self::Change(node) => (node, None),
            Self::Ability(node, program) => (node, Some(program)),
        };
        let mut part = group::part(NodeAbility::Static(node), PartRole::Printed);
        part.condition = condition;
        part
    }
}

/// Where the engine asks a rule, and with it the guard.
enum Place {
    /// At each declaration, from the contributions that select the attacker
    /// or the blocker (rules 508.1c, 508.1d and 509.1b).
    Declaration(Program),
    /// The rule stays on the ability. The engine asks the ability's condition
    /// program each time that it reads the rule.
    Ability,
}

/// Guard `node` with the condition. A change that already holds a condition
/// keeps that form.
pub(super) fn lower(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    printed: &ir::Condition,
    node: NodeStatic,
    guard: Guard,
) -> Lowered<Guarded> {
    if asks_guard(&node) {
        return group_rule(lowering, ability, printed, node).map(Guarded::Change);
    }
    if let Some(changed) =
        lowering.trial(|lowering| conditional(lowering, ability, node.clone(), guard.clone()))
    {
        return Ok(Guarded::Change(changed));
    }
    let Some(place) = place(lowering, &node) else {
        return conditional(lowering, ability, node, guard).map(Guarded::Change);
    };
    check_ignore_permission(lowering, ability, &node)?;
    let place = place.map_err(|gap| lowering.refuse(TYPE, ability, NodeCapability::Engine(gap)))?;
    // A rule of a declaration reads what the layers leave.
    let program = lowering.field("condition", |lowering| match place {
        Place::Declaration(_) => declared_program(lowering, printed),
        Place::Ability => guard_program(lowering, printed),
    })?;
    Ok(match place {
        Place::Declaration(rule) => {
            let mut selected = source_contribution(rule, Vec::new(), false);
            if let Some(contribution) = &mut selected.contribution {
                contribution.condition = Some(EffectCondition::Program(Box::new(program)));
            }
            Guarded::Change(selected)
        }
        Place::Ability => {
            let mut node = node;
            // The effect states the rule again, without the guard.
            if matches!(
                decode_static_restriction(&node.program),
                Ok(StaticRestriction::SpellCantBeCountered)
            ) {
                node.effects.clear();
            }
            if node.zones.is_none() {
                node.zones.clone_from(&lowering.zones);
            }
            Guarded::Ability(node, program)
        }
    })
}

/// A rule on a described group. The contribution keeps its selector, and the
/// engine asks the program where it reads the rule of a selected object.
fn group_rule(
    lowering: &mut Lowering,
    ability: &ir::Ability,
    printed: &ir::Condition,
    mut node: NodeStatic,
) -> Lowered<NodeStatic> {
    let guard = match &mut node.contribution {
        Some(contribution) if contribution.condition.is_none() => &mut contribution.condition,
        Some(_) | None => {
            return Err(lowering.refuse(
                TYPE,
                ability,
                NodeCapability::Engine("guarded group rule"),
            ));
        }
    };
    // A rule of a declaration reads what the layers leave.
    let declared = crate::decode_static_operations(&node.program).is_ok_and(|operations| {
        operations
            .iter()
            .all(vizier_content_magic::asked_only_at_declaration)
    });
    let program = lowering.field("condition", |lowering| {
        if declared {
            declared_program(lowering, printed)
        } else {
            guard_program(lowering, printed)
        }
    })?;
    *guard = Some(EffectCondition::Program(Box::new(program)));
    Ok(node)
}

/// The place of the one rule that `node` states, or the name of a rule whose
/// place asks no guard. `None` is not such a rule.
fn place(lowering: &Lowering, node: &NodeStatic) -> Option<Result<Place, &'static str>> {
    if let Some(permissions) = decode_static_play_permissions(&node.program) {
        // The engine reads the ability's condition each time it reads the
        // permission, in the zone the ability functions in (rule 113.6).
        return (node.contribution.is_none() && node.grant.is_none() && !permissions.is_empty())
            .then(|| on_ability(node.effects.is_empty()));
    }
    if vizier_content_magic::decode_keyword_cost_offer(&node.program).is_some() {
        return (node.contribution.is_none() && node.grant.is_none())
            .then(|| on_ability(node.effects.is_empty()));
    }
    if decode_static_library_top_permission(&node.program).is_ok() {
        return (node.contribution.is_none() && node.grant.is_none())
            .then(|| on_ability(node.effects.is_empty()));
    }
    // A rule of another zone or of a selected object has its own owner.
    if lowering.zones.is_some()
        || node.zones.is_some()
        || node.contribution.is_some()
        || node.grant.is_some()
    {
        return None;
    }
    if let Ok(restriction) = decode_static_restriction(&node.program) {
        return Some(restriction_place(&restriction, node));
    }
    // "Must be blocked if able" of the source: each declaration reads it
    // from the contributions, which ask the guard (rule 509.1c).
    if matches!(
        vizier_content_magic::decode_static_operations(&node.program).as_deref(),
        Ok([StaticOperation::MustBeBlockedIfAble])
    ) {
        return Some(declared(
            matches!(
                node.effects.as_slice(),
                [EffectSpec::StaticEffectDiscardMayTopdeck(
                    crate::StaticRuleEffect::MustBeBlockedIfAble
                )]
            ),
            node.program.clone(),
        ));
    }
    if let Ok(permission) = decode_static_land_play_permission(&node.program) {
        return Some(match permission {
            StaticLandPlayPermission::Additional(_)
            | StaticLandPlayPermission::EachPlayerAdditional(_)
            | StaticLandPlayPermission::Unlimited
            | StaticLandPlayPermission::FromGraveyard => on_ability(node.effects.is_empty()),
        });
    }
    decode_static_cost_modifier(&node.program)
        .ok()
        .map(|modifier| cost_place(modifier, node.effects.is_empty()))
}

/// An effect beside the rule can give the catalog a contribution of its own,
/// which the guard would not reach.
fn on_ability(exact: bool) -> Result<Place, &'static str> {
    if exact {
        Ok(Place::Ability)
    } else {
        Err("guarded rule effect")
    }
}

fn declared(exact: bool, rule: Program) -> Result<Place, &'static str> {
    if exact {
        Ok(Place::Declaration(rule))
    } else {
        Err("guarded rule effect")
    }
}

fn restriction_place(
    restriction: &StaticRestriction,
    node: &NodeStatic,
) -> Result<Place, &'static str> {
    use StaticRestriction as R;
    let effects = node.effects.as_slice();
    let rule = || node.program.clone();
    match restriction {
        // The engine reads an unselected "can't attack" as a rule for every
        // creature of the controller, so the source's own is selected.
        R::CantAttack => declared(effects.is_empty(), rule()),
        R::CantBlock => declared(
            matches!(
                effects,
                [EffectSpec::StaticBlockPowerRestriction(
                    BlockPowerRestriction::Any
                )]
            ),
            rule(),
        ),
        // The inclusive minimum rules out every power, including negatives.
        R::CantBeBlocked => declared(
            matches!(
                effects,
                [EffectSpec::StaticCantBeBlockedByWalls(
                    BlockProhibition::All
                )]
            ),
            crate::compiler_effects::constant_restriction_program(
                vec![i64::MIN],
                RestrictionKind::CantBeBlockedByBlockerPowerAtLeast,
            ),
        ),
        R::AttacksEachCombatIfAble => declared(
            matches!(effects, [EffectSpec::StaticAttacksEachCombatIfAble]),
            rule(),
        ),
        R::AdditionalBlockCapacity { .. }
        | R::CanBlockAnyNumber
        | R::DamageInterception { .. }
        | R::DamageRule(_)
        | R::DrawRule(_)
        // Each place that reads one of these asks the live rules, which ask the
        // guard.
        | R::Prohibition { .. }
        | R::DescribedBlock { .. }
        | R::ByPlayer { .. }
        | R::SpellRule { .. }
        | R::ControllerDamageKeepsLife
        | R::ControllerGainsLifeFromRadiation
        | R::ControllerHasHexproof
        | R::PlayersHaveHexproof
        // Each land play asks the live rules.
        | R::PlayersCantPlayLands
        | R::ControllerIgnoresOpponentsHexproof
        | R::ControllerIgnoresOpponentsCreatureHexproof
        | R::CountRule(_)
        | R::MaximumHandSize { .. }
        // The engine asks the guard of the ability that states it.
        | R::ReplaceGameLossWithBody
        | R::ReplaceActionWithBody { .. }
        // "While you have 5 or less life, you gain twice that much".
        | R::IncreaseLifeGain { .. }
        | R::MultiplyLifeGain { .. } => on_ability(effects.is_empty()),
        R::DoesNotUntapDuringControllersUntapStep { subject } => on_ability(matches!(
            (subject, effects),
            (
                UntapRestrictionSubject::Source,
                [EffectSpec::StaticUntapRestriction(
                    UntapRestrictionSubject::Source
                )]
            ) | (
                UntapRestrictionSubject::AttachedObject,
                [EffectSpec::StaticUntapRestriction(
                    UntapRestrictionSubject::AttachedObject
                )]
            )
        )),
        // The casting owner reads the ability without a condition.
        R::CastingAbility(_) => Err("guarded casting ability"),
        R::CantAttackUnlessDefenderControlsBasicLand { .. }
        | R::CantAttackIfDefenderControlsUntappedCreaturePowerAtLeast { .. }
        | R::CantAttackUnlessOtherCreaturesAttack { .. }
        | R::CantAttackOwner
        | R::CantAttackOwnerOrPlaneswalkers
        | R::CantAttackPlayerItAttacked => Err("guarded attack restriction"),
        R::BlockCapacityPerEquipment => Err("guarded counted block capacity"),
        R::CanBlockOnlyFlying
        | R::CantBlockAttackerPowerAtLeast { .. }
        | R::CantBlockAttackerColorPowerAtLeast { .. }
        | R::CantBlockAttackerPowerAtLeastUnlessPaid { .. }
        | R::CantBlockUnlessOtherCreaturesBlock { .. } => Err("guarded block restriction"),
        R::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent
        | R::CantBeBlockedByMoreThanOne
        | R::CantBeBlockedByBlockerPowerAtLeast { .. }
        | R::CantBeBlockedByLowerPower
        | R::CantBeBlockedByGreaterPower
        | R::CantBeBlockedExceptByThreeOrMore
        | R::BlockedOnlyByAll
        | R::CantBeBlockedByWalls
        | R::BlockableOnlyByWallsOrFlying
        | R::ProtectionFromArtifacts
        | R::ProtectionFromInstants
        | R::CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand { .. }
        | R::CantBeBlockedByPermanentTypes { .. }
        | R::CantBeBlockedByBlockerPowerAtMost { .. }
        | R::CantBeBlockedByColors { .. }
        | R::CantBeBlockedByKeyword { .. }
        | R::LandwalkSubtype { .. }
        | R::LandwalkLandQuality(_)
        | R::SnowLandwalkSubtype { .. }
        | R::LandwalkDoesNotApply => Err("guarded evasion restriction"),
        R::AssignCombatDamageUsingToughness
        | R::LethalDamageUsesPower
        | R::MayAssignCombatDamageAsUnblocked
        | R::RedirectUnblockedCombatDamageToSource
        | R::AttackingPlayerChoosesBlocks
        | R::AttackInChosenDirection(_)
        | R::DefenderAssignsAttackersDamage => Err("guarded combat damage rule"),
        R::CantActivateAbilities | R::TapPowerBonus { .. } => Err("guarded activation rule"),
        R::CantPhaseIn | R::CantPhaseOut => Err("guarded phasing rule"),
        R::MayChooseNotToUntapSource | R::UntapMaximum { .. } | R::PlayersSkipUntapSteps => {
            Err("guarded untap rule")
        }
        R::OptionalSkipTurnWhileTapped
        | R::OptionalSkipDrawDuringDrawStep
        | R::SkipDrawDuringDrawStep
        | R::OptionalSkipDrawStepGainLife { .. }
        | R::RevealFirstDraw { .. }
        | R::ReplaceDrawWithRevealTopCreature
        | R::RevealedDrawDeniableForLife { .. } => Err("guarded turn or draw rule"),
        R::CantLoseForLifeTotal
        | R::ControllerPlaneswalkersKeepZeroLoyalty
        | R::PlayersCantGainLife
        | R::ReplaceLifeGainWithDraw => Err("guarded life rule"),
        R::PlayWithHandRevealed
        | R::PlayersHandsRevealed
        | R::OpponentsHandsRevealed
        | R::PlayersTopCardsRevealed
        | R::EffectDiscardMayTopdeck
        | R::OpponentDiscardToBattlefield { .. } => Err("guarded hand rule"),
        // The targeting check asks the guard of the ability that states it.
        R::TapOthersForMana { .. } => Err("guarded mana activation permission"),
        R::ControllerHasShroud => Err("guarded player shroud"),
        R::ControllerHasProtection(_) => Err("guarded player protection"),
        R::GraveyardCardsCantBeTargeted => Err("guarded graveyard targeting ban"),
        R::KeepsUnspentMana { .. } | R::UnspentManaBecomes { .. } => {
            Err("guarded unspent mana rule")
        }
        // Devotion is read before the layers that evaluate a guard (700.5a).
        R::ControllerDevotionBonus { .. } => Err("guarded devotion bonus"),
        R::AdditionalVote { .. } => Err("guarded voting rule"),
        R::Dredge { .. }
        | R::AuraSacrificeForIndestructible
        | R::EnchantedCreatureWouldDieReturnToHand
        | R::LandsCantEnterBattlefield
        | R::GraveyardExile(_)
        | R::DyingSourceToLibrary { .. }
        | R::SourceToLibraryShuffled
        | R::SourceLeavesBattlefieldExile
        | R::CountersFollowBetweenZones
        | R::RegeneratesWhenDestroyed
        | R::CountersReplaceDestruction
        | R::RollExtraDie
        | R::ReplaceLifeGain { .. }
        | R::OpponentsPermanentTypesEnterTapped { .. }
        | R::PermanentsEnterTapped
        | R::PermanentTypesEnterTapped { .. } => Err("guarded zone change rule"),
        R::CantCastSpellsOrPlayLandsFromOriginalExpansion { .. }
        | R::SpellLimitPerTurn { .. }
        | R::DrawLimitPerTurn { .. }
        | R::SkipExtraTurns { .. }
        | R::SplitSecond
        | R::FlashWithCleanupSacrifice
        | R::ControllerCreatureSpellsCantBeCountered
        | R::OpponentsCantCastSpellsDuringControllersTurn
        | R::OpponentsCantCastSpellsWithManaValueAtMost { .. }
        | R::OpponentsMustChooseFlagbearer
        | R::SpellPaidOnlyWith(_) => Err("guarded spell rule"),
        // The counter check asks the guard of the ability that states it.
        R::SpellCantBeCountered => on_ability(matches!(
            effects,
            []
                | [EffectSpec::StaticEffectDiscardMayTopdeck(
                    crate::StaticRuleEffect::SpellCantBeCountered
                )]
        )),
        R::TriggerRule => on_ability(matches!(
            effects,
            [EffectSpec::StaticEffectDiscardMayTopdeck(
                crate::StaticRuleEffect::Trigger(_)
            )]
        )),
        R::CastOnlyIf => Err("guarded casting condition"),
        R::HeldAsCast => Err("guarded condition kept as cast"),
        R::FlashIfCondition => Err("guarded conditional flash"),
        R::DoubleDamageFromControlledOddManaSources | R::DamageSourceColorOverride { .. } => {
            Err("guarded damage rule")
        }
    }
}

/// A rule for the cost of spells is asked as a total cost is determined
/// (rule 601.2f). A spell's own reduction has its condition from the casting
/// owner, and the offer of a targeted or turn-up cost asks no guard.
fn cost_place(modifier: StaticCostModifier<'_>, exact: bool) -> Result<Place, &'static str> {
    use StaticCostModifier as C;
    match modifier {
        C::Spell { .. }
        | C::InstantSorcerySpellReduction { .. }
        | C::SpellReduction { .. }
        | C::FilteredSpellIncrease { .. }
        | C::FilteredSpellReduction { .. }
        | C::SpellSubtypeReduction { .. }
        | C::SpellChosenCardTypeReduction { .. }
        | C::SpellChosenColorReduction { .. }
        | C::SpellGraveyardNameReduction { .. }
        | C::FilteredSpellAdjustment { .. }
        | C::ActivationAdjustment { .. }
        | C::SpellColored { .. } => on_ability(exact),
        C::SelfSpellReductionIfControlsSubtype { .. }
        | C::SelfSpellReductionIfOpponentCounters { .. }
        | C::SelfSpellReductionByCount { .. }
        | C::SelfSpellReductionIfBargained { .. }
        | C::SelfSpellReductionIfControllerAttacked { .. }
        | C::SelfSpellReductionIfTargetsTappedCreature { .. }
        | C::SelfSpellReductionIfCondition { .. }
        | C::SelfSpellReductionIfTargetMatches { .. }
        | C::SelfSpellIncreaseIfTargetMatches { .. } => Err("guarded own spell cost"),
        C::SpellTargetReduction { .. } => Err("guarded targeted cost"),
        C::MorphCostIncrease { .. } => Err("guarded turn face up cost"),
        C::ActivatedAbility { .. } | C::ControllerNonmanaActivationReduction { .. } => {
            Err("guarded activation cost")
        }
        C::CommanderSpellReductionPerCast => Err("guarded commander cost"),
        C::SpellSacrificeSwampPerBlackManaSymbol
        | C::ActivatedAbilitySacrificeSwampPerBlackManaSymbol => Err("guarded sacrifice cost"),
    }
}
