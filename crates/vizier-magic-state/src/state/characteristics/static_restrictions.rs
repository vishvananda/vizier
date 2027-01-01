use std::collections::BTreeSet;
use vizier_content_magic::{
    BlockOperand, DefinitionCatalog, GrantedKeyword, ManaColor, PermanentType, RuleOperand,
    StaticObjectFilter, StaticOperation, StaticTargetingOrigin,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::CombatCharge;

use super::{
    CharacteristicError, CharacteristicRules, derive_characteristics_shared, derive_without_static,
    matching_static_contributions, rule_contributions,
};
use crate::state::MagicState;

fn observer_free_permanent(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> bool {
    !crate::state::verifying_memos()
        && state.objects().get(object).is_some_and(|value| {
            matches!(value.role, crate::state::ObjectRole::Permanent(_))
                && state.has_static_free_battlefield(value.game, catalog, rules)
        })
}

pub fn cant_be_blocked_by_permanent_types(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<Vec<Vec<PermanentType>>, CharacteristicError> {
    if observer_free_permanent(state, catalog, rules, object) {
        return Ok(Vec::new());
    }
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        rule_contributions(state, catalog, rules, object, &current, |operation| {
            matches!(
                operation,
                StaticOperation::CantBeBlockedByPermanentTypes { .. }
            )
        })?
        .into_iter()
        .filter_map(|contribution| match contribution.operation {
            StaticOperation::CantBeBlockedByPermanentTypes { permanent_types } => {
                Some(permanent_types)
            }
            _ => None,
        })
        .collect(),
    )
}

/// One component of a cost paid while declaring an attacker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttackLandSacrificeRequirement {
    pub count: u16,
    pub basic_land_type: Option<vizier_content_magic::BasicLandType>,
}

/// Every land-sacrifice requirement this object carries while attacking.
/// Separate contributions remain distinct so a subtype-restricted cost cannot
/// be paid with an arbitrary land selected for another contribution.
pub fn attack_land_sacrifice_requirements(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<Vec<AttackLandSacrificeRequirement>, CharacteristicError> {
    if observer_free_permanent(state, catalog, rules, object) {
        return Ok(Vec::new());
    }
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        rule_contributions(state, catalog, rules, object, &current, |operation| {
            matches!(
                operation,
                StaticOperation::CantAttackUnlessControllerSacrificesLand
                    | StaticOperation::CantAttackUnlessControllerSacrificesBasicLands { .. }
            )
        })?
        .into_iter()
        .filter_map(|contribution| match contribution.operation {
            StaticOperation::CantAttackUnlessControllerSacrificesLand => {
                Some(AttackLandSacrificeRequirement {
                    count: 1,
                    basic_land_type: None,
                })
            }
            StaticOperation::CantAttackUnlessControllerSacrificesBasicLands {
                count,
                basic_land_type,
            } => Some(AttackLandSacrificeRequirement {
                count,
                basic_land_type: Some(basic_land_type),
            }),
            _ => None,
        })
        .collect(),
    )
}

/// The price of one, or that price for each of what the count program of the
/// rule counts (rule 508.1h).
fn counted_cost(
    state: &MagicState,
    rules: &CharacteristicRules,
    source: ObjectId,
    value: Option<vizier_content_magic::StaticContributionValue>,
    unit: u32,
) -> Result<u32, CharacteristicError> {
    let Some(value) = value else {
        return Ok(unit);
    };
    let count = super::static_contribution::scaled_count(state, rules, source, value)?;
    u32::try_from(count.max(0))
        .ok()
        .and_then(|count| unit.checked_mul(count))
        .ok_or(CharacteristicError::NumericOverflow)
}

pub fn attack_controller_mana_cost(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<u32, CharacteristicError> {
    if observer_free_permanent(state, catalog, rules, object) {
        return Ok(0);
    }
    let current = derive_characteristics_shared(state, catalog, rules, object)?;
    let mut query = super::CharacteristicQuery::reference(state, catalog, rules);
    let mut total = 0_u32;
    for contribution in matching_static_contributions(state, catalog, rules, object, &current)? {
        let StaticOperation::CantAttackUnlessControllerPays { generic_cost } =
            contribution.operation
        else {
            continue;
        };
        if contribution.condition_holds(&mut query)? {
            let cost = counted_cost(
                state,
                rules,
                contribution.source,
                contribution.value,
                generic_cost,
            )?;
            total = total
                .checked_add(cost)
                .ok_or(CharacteristicError::NumericOverflow)?;
        }
    }
    Ok(total)
}

/// The generic mana that attacking `defending_player`, or with `planeswalker`
/// a planeswalker that player controls, costs this attacker (rules 508.1h-j).
/// Each static ability charges separately, while its condition holds.
pub fn attack_defender_mana_cost(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    defending_player: PlayerId,
    planeswalker: bool,
) -> Result<u32, CharacteristicError> {
    if observer_free_permanent(state, catalog, rules, object) {
        return Ok(0);
    }
    let current = derive_characteristics_shared(state, catalog, rules, object)?;
    let mut query = super::CharacteristicQuery::reference(state, catalog, rules);
    let mut total = 0_u32;
    for contribution in matching_static_contributions(state, catalog, rules, object, &current)? {
        let StaticOperation::CantAttackSourceControllerUnlessPaid {
            generic_cost,
            player,
            planeswalkers,
        } = contribution.operation
        else {
            continue;
        };
        let charged = if planeswalker { planeswalkers } else { player };
        if charged
            && contribution.source_controller == defending_player
            && contribution.condition_holds(&mut query)?
        {
            total = total
                .checked_add(counted_cost(
                    state,
                    rules,
                    contribution.source,
                    contribution.value,
                    generic_cost,
                )?)
                .ok_or(CharacteristicError::NumericOverflow)?;
        }
    }
    Ok(total)
}

pub fn block_controller_mana_cost(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<u32, CharacteristicError> {
    if observer_free_permanent(state, catalog, rules, object) {
        return Ok(0);
    }
    let current = derive_characteristics_shared(state, catalog, rules, object)?;
    let mut query = super::CharacteristicQuery::reference(state, catalog, rules);
    let mut total = 0_u32;
    for contribution in matching_static_contributions(state, catalog, rules, object, &current)? {
        let StaticOperation::CantBlockUnlessControllerPays { generic_cost } =
            contribution.operation
        else {
            continue;
        };
        if contribution.condition_holds(&mut query)? {
            let cost = counted_cost(
                state,
                rules,
                contribution.source,
                contribution.value,
                generic_cost,
            )?;
            total = total
                .checked_add(cost)
                .ok_or(CharacteristicError::NumericOverflow)?;
        }
    }
    Ok(total)
}

/// What blocking the creatures of these controllers costs `object` by the
/// rules that charge for blocking their source's controller (rules 509.1d-f).
/// Each static ability charges once, while its condition holds.
pub fn block_source_controller_charge(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    blocked_controllers: &BTreeSet<PlayerId>,
) -> Result<CombatCharge, CharacteristicError> {
    if observer_free_permanent(state, catalog, rules, object) {
        return Ok(CombatCharge::default());
    }
    let current = derive_characteristics_shared(state, catalog, rules, object)?;
    let mut query = super::CharacteristicQuery::reference(state, catalog, rules);
    let mut total = CombatCharge::default();
    for contribution in matching_static_contributions(state, catalog, rules, object, &current)? {
        let StaticOperation::CantBlockSourceControllerUnlessPaid { amount, unit } =
            contribution.operation
        else {
            continue;
        };
        if blocked_controllers.contains(&contribution.source_controller)
            && contribution.condition_holds(&mut query)?
        {
            let cost = counted_cost(
                state,
                rules,
                contribution.source,
                contribution.value,
                amount,
            )?;
            total = total.and(CombatCharge::of(unit, cost));
        }
    }
    Ok(total)
}

pub fn attacks_alone(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<bool, CharacteristicError> {
    if observer_free_permanent(state, catalog, rules, object) {
        return Ok(false);
    }
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        rule_contributions(state, catalog, rules, object, &current, |operation| {
            matches!(operation, StaticOperation::AttacksAlone)
        })?
        .into_iter()
        .any(|contribution| contribution.operation == StaticOperation::AttacksAlone),
    )
}

/// The attach-only host predicates contributed to `object` (rules 301.5 and
/// 704.5n). Read directly so a stable battlefield never skips them.
pub fn attach_only_to(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<Vec<(vizier_rules::ObjectPredicate, Vec<String>)>, CharacteristicError> {
    let current = derive_characteristics_shared(state, catalog, rules, object)?;
    let mut found = Vec::new();
    for contribution in matching_static_contributions(state, catalog, rules, object, &current)? {
        if let StaticOperation::AttachOnlyTo { hosts, operands } = contribution.operation {
            let words = operands
                .into_iter()
                .filter_map(|operand| match operand {
                    vizier_content_magic::RuleOperand::Word(word) => Some(word),
                    vizier_content_magic::RuleOperand::You
                    | vizier_content_magic::RuleOperand::Source
                    | vizier_content_magic::RuleOperand::ChosenPlayer
                    | vizier_content_magic::RuleOperand::SourcePower
                    | vizier_content_magic::RuleOperand::SourceToughness
                    | vizier_content_magic::RuleOperand::HostPower
                    | vizier_content_magic::RuleOperand::HostToughness
                    | vizier_content_magic::RuleOperand::Number(_)
                    | vizier_content_magic::RuleOperand::Counted { .. } => None,
                })
                .collect();
            found.push((hosts, words));
        }
    }
    Ok(found)
}

pub fn combat_participation_restrictions(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<Vec<vizier_content_magic::StaticRestriction>, CharacteristicError> {
    let player = derive_characteristics_shared(state, catalog, rules, object)?.controller;
    combat_participation_restrictions_for_player(state, catalog, rules, object, player)
}

pub fn combat_participation_restrictions_for_player(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    restriction_player: Option<PlayerId>,
) -> Result<Vec<vizier_content_magic::StaticRestriction>, CharacteristicError> {
    if !crate::state::verifying_memos()
        && let Some(value) = state.objects().get(object)
        && matches!(value.role, crate::state::ObjectRole::Permanent(_))
        && state.has_static_free_battlefield(value.game, catalog, rules)
    {
        return Ok(Vec::new());
    }
    // A rule applies after every characteristic layer (rule 613.11), so a
    // group reads the current types and controller of the object.
    let current = derive_characteristics_shared(state, catalog, rules, object)?;
    let mut restrictions = Vec::new();
    let mut query = super::CharacteristicQuery::reference(state, catalog, rules);
    for contribution in super::static_matching::matching_in_layers(
        state,
        catalog,
        rules,
        object,
        &current,
        super::static_matching::LayersRead::Blocking,
    )? {
        if crate::state::ignored_restrictions::ignored(
            state,
            contribution.source,
            contribution.source_ability,
            restriction_player,
        ) {
            continue;
        }
        let restriction = match contribution.operation {
            StaticOperation::CantBeBlockedByMoreThanOne => Some(vizier_content_magic::StaticRestriction::CantBeBlockedByMoreThanOne),
            StaticOperation::CantBeBlockedExceptByThreeOrMore => Some(vizier_content_magic::StaticRestriction::CantBeBlockedExceptByThreeOrMore),
            StaticOperation::MayAssignCombatDamageAsUnblocked => Some(vizier_content_magic::StaticRestriction::MayAssignCombatDamageAsUnblocked),
            StaticOperation::CantBeBlockedByGreaterPower => Some(vizier_content_magic::StaticRestriction::CantBeBlockedByGreaterPower),
            StaticOperation::AdditionalBlockCapacity { additional } => Some(
                vizier_content_magic::StaticRestriction::AdditionalBlockCapacity { additional },
            ),
            StaticOperation::AttacksEachCombatIfAble => {
                Some(vizier_content_magic::StaticRestriction::AttacksEachCombatIfAble)
            }
            StaticOperation::AssignCombatDamageUsingToughness => Some(vizier_content_magic::StaticRestriction::AssignCombatDamageUsingToughness),
            StaticOperation::LethalDamageUsesPower => Some(
                vizier_content_magic::StaticRestriction::LethalDamageUsesPower,
            ),
            StaticOperation::CantAttack => Some(vizier_content_magic::StaticRestriction::CantAttack),
            StaticOperation::CantBlock => Some(vizier_content_magic::StaticRestriction::CantBlock),
            StaticOperation::CantBeBlockedByDescribed {
                ref blockers,
                ref operands,
            } => Some(described_block(
                state,
                catalog,
                rules,
                (contribution.source, contribution.source_controller),
                (vizier_rules::ProhibitedAct::BlockAffected, blockers, operands),
            )?),
            StaticOperation::CantBlockDescribed {
                ref attackers,
                ref operands,
            } => Some(described_block(
                state,
                catalog,
                rules,
                (contribution.source, contribution.source_controller),
                (vizier_rules::ProhibitedAct::BlockByAffected, attackers, operands),
            )?),
            StaticOperation::RequiredBlockers {
                each,
                ref blockers,
                ref operands,
            } => Some(described_block(
                state,
                catalog,
                rules,
                (contribution.source, contribution.source_controller),
                (vizier_rules::ProhibitedAct::RequireBlockBy { each }, blockers, operands),
            )?),
            StaticOperation::RequiredCompanion {
                act,
                ref companions,
                ref operands,
            } => Some(described_block(
                state,
                catalog,
                rules,
                (contribution.source, contribution.source_controller),
                (act, companions, operands),
            )?),
            StaticOperation::DraggedAttackers {
                ref followers,
                ref operands,
            } => Some(described_block(
                state,
                catalog,
                rules,
                (contribution.source, contribution.source_controller),
                (vizier_rules::ProhibitedAct::DragsAttackers, followers, operands),
            )?),
            StaticOperation::ByPlayer {
                rule,
                ref predicate,
                ref operands,
            } => Some(vizier_content_magic::StaticRestriction::ByPlayer {
                rule,
                predicate: predicate.clone(),
                operands: operands
                    .iter()
                    .filter_map(|operand| match operand {
                        RuleOperand::Word(word) => Some(BlockOperand::Word(word.clone())),
                        RuleOperand::Number(number) => Some(BlockOperand::Number(*number)),
                        // The decoder admits words and stated counts here.
                        RuleOperand::You
                        | RuleOperand::ChosenPlayer
                        | RuleOperand::SourcePower
                        | RuleOperand::SourceToughness
                        | RuleOperand::HostPower
                        | RuleOperand::HostToughness
                        | RuleOperand::Source
                        | RuleOperand::Counted { .. } => None,
                    })
                    .collect(),
                you: contribution.source_controller,
            }),
            StaticOperation::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent => Some(
                vizier_content_magic::StaticRestriction::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent,
            ),
            StaticOperation::CantActivateAbilities => Some(vizier_content_magic::StaticRestriction::CantActivateAbilities),
            StaticOperation::Prohibited(act) => Some(vizier_content_magic::StaticRestriction::Prohibition {
                act,
                predicate: None,
                words: Vec::new(),
            }),
            StaticOperation::CantAttackUnlessOtherCreaturesAttack { minimum } => Some(
                vizier_content_magic::StaticRestriction::CantAttackUnlessOtherCreaturesAttack {
                    minimum,
                },
            ),
            StaticOperation::CantBlockUnlessOtherCreaturesBlock { minimum } => Some(
                vizier_content_magic::StaticRestriction::CantBlockUnlessOtherCreaturesBlock {
                    minimum,
                },
            ),
            StaticOperation::CantBeBlockedByBlockerPowerAtLeast { minimum_power } => Some(
                vizier_content_magic::StaticRestriction::CantBeBlockedByBlockerPowerAtLeast { minimum_power },
            ),
            StaticOperation::CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand {
                minimum_power,
            } => Some(
                vizier_content_magic::StaticRestriction::CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand {
                    minimum_power,
                },
            ),
            _ => None,
        };
        // Every restriction keeps its guard. Ask it at this declaration; for
        // a selected creature the guard's source can be its Aura.
        if let Some(restriction) = restriction
            && contribution.condition_holds(&mut query)?
        {
            restrictions.push(restriction);
        }
    }
    if super::suspect::blocking_restriction(&mut query, object, &current)? {
        restrictions.push(vizier_content_magic::StaticRestriction::CantBlock);
    }
    Ok(restrictions)
}

pub fn cant_attack_source_controller(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    defending_player: PlayerId,
    planeswalker: bool,
) -> Result<bool, CharacteristicError> {
    let current = derive_characteristics_shared(state, catalog, rules, object)?;
    Ok(
        rule_contributions(state, catalog, rules, object, &current, |operation| {
            matches!(
                operation,
                StaticOperation::CantAttackSourceController
                    | StaticOperation::CantAttackSourceControllerOrPlaneswalkers
            )
        })?
        .into_iter()
        .any(|contribution| {
            let forbids = contribution.operation
                == StaticOperation::CantAttackSourceControllerOrPlaneswalkers
                || (!planeswalker
                    && contribution.operation == StaticOperation::CantAttackSourceController);
            forbids && contribution.source_controller == defending_player
        }),
    )
}

pub fn cant_be_blocked_by_colors(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<Vec<ManaColor>, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        rule_contributions(state, catalog, rules, object, &current, |operation| {
            matches!(operation, StaticOperation::CantBeBlockedByColors(_))
        })?
        .into_iter()
        .filter_map(|contribution| match contribution.operation {
            StaticOperation::CantBeBlockedByColors(colors) => Some(colors),
            _ => None,
        })
        .flatten()
        .collect(),
    )
}

pub fn targeting_restrictions(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<Vec<(StaticTargetingOrigin, TargetingRestriction)>, CharacteristicError> {
    let current = derive_characteristics_shared(state, catalog, rules, object)?;
    Ok(
        rule_contributions(state, catalog, rules, object, &current, |operation| {
            matches!(
                operation,
                StaticOperation::CantBeTargetedByPermanentTypes { .. }
                    | StaticOperation::CantBeTargetedByColor { .. }
            )
        })?
        .into_iter()
        .filter_map(|contribution| match contribution.operation {
            StaticOperation::CantBeTargetedByPermanentTypes {
                origin,
                permanent_types,
            } => Some((
                origin,
                TargetingRestriction::PermanentTypes(permanent_types),
            )),
            StaticOperation::CantBeTargetedByColor { origin, color } => {
                Some((origin, TargetingRestriction::SourceColor(color)))
            }
            _ => None,
        })
        .collect(),
    )
}

/// The players whose spells and abilities ignore the hexproof of `object`:
/// the controllers of the sources of such rules. Work: one pass over the
/// rules of the object.
pub fn ignored_hexproof_controllers(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<Vec<PlayerId>, CharacteristicError> {
    let current = derive_characteristics_shared(state, catalog, rules, object)?;
    let mut query = super::CharacteristicQuery::reference(state, catalog, rules);
    let mut found = Vec::new();
    for contribution in matching_static_contributions(state, catalog, rules, object, &current)? {
        if contribution.operation
            == StaticOperation::Prohibited(vizier_rules::ProhibitedAct::IgnoredHexproof)
            && contribution.condition_holds(&mut query)?
        {
            found.push(contribution.source_controller);
        }
    }
    Ok(found)
}

/// One rule that keeps the spells or abilities with described sources from
/// targeting an object (rules 115.4 and 702.11b).
pub struct DescribedTargeting {
    pub by: vizier_rules::TargetedBy,
    pub predicate: Option<vizier_rules::ObjectPredicate>,
    /// The inputs of the predicate: subtype words and the controller of the
    /// source of the rule.
    pub operands: Vec<vizier_content_magic::RuleOperand>,
    /// The controller of the source of the rule.
    pub you: PlayerId,
    /// The rule is a "hexproof from" a described quality (rule 702.11d), so a
    /// permission to ignore hexproof lifts it (rule 702.11e).
    pub hexproof: bool,
}

pub fn described_targeting_restrictions(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<Vec<DescribedTargeting>, CharacteristicError> {
    let current = derive_characteristics_shared(state, catalog, rules, object)?;
    let mut query = super::CharacteristicQuery::reference(state, catalog, rules);
    let mut found = Vec::new();
    for contribution in matching_static_contributions(state, catalog, rules, object, &current)? {
        if !matches!(
            contribution.operation,
            StaticOperation::CantBeTargetedBy { .. }
        ) || !contribution.condition_holds(&mut query)?
        {
            continue;
        }
        let you = contribution.source_controller;
        let marker = StaticObjectFilter::HasKeyword(GrantedKeyword::HexproofFromDescribed);
        let hexproof = catalog
            .ability(contribution.source_ability)
            .is_some_and(|ability| {
                ability
                    .static_contributions
                    .iter()
                    .any(|part| part.selector.object_filter == Some(marker))
            });
        if let StaticOperation::CantBeTargetedBy {
            by,
            predicate,
            operands,
        } = contribution.operation
        {
            found.push(DescribedTargeting {
                by,
                predicate,
                operands,
                you,
                hexproof,
            });
        }
    }
    Ok(found)
}

pub fn targeting_requires_combat_history(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<bool, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        rule_contributions(state, catalog, rules, object, &current, |operation| {
            matches!(
                operation,
                StaticOperation::CantBeTargetedBySpellsUnlessAttackedOrBlocked
            )
        })?
        .into_iter()
        .any(|contribution| {
            contribution.operation == StaticOperation::CantBeTargetedBySpellsUnlessAttackedOrBlocked
        }),
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetingRestriction {
    PermanentTypes(Vec<PermanentType>),
    SourceColor(ManaColor),
}

pub fn aura_attachment_prohibited(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    aura: ObjectId,
    existing_attachment: bool,
) -> Result<bool, CharacteristicError> {
    let current = derive_characteristics_shared(state, catalog, rules, object)?;
    Ok(
        rule_contributions(state, catalog, rules, object, &current, |operation| {
            matches!(operation, StaticOperation::AuraAttachmentRestriction { .. })
        })?
        .into_iter()
        .any(|contribution| {
            let StaticOperation::AuraAttachmentRestriction {
                source_attachment_exempt,
                preserve_existing,
            } = contribution.operation
            else {
                return false;
            };
            !(existing_attachment && preserve_existing
                || source_attachment_exempt && contribution.source == aura)
        }),
    )
}

pub fn controller_change_to_other_player_prohibited(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    new_controller: PlayerId,
) -> Result<bool, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        rule_contributions(state, catalog, rules, object, &current, |operation| {
            matches!(
                operation,
                StaticOperation::ControllerChangeToOtherPlayerRestriction
            )
        })?
        .into_iter()
        .any(|contribution| {
            contribution.source_controller != new_controller
                && contribution.operation
                    == StaticOperation::ControllerChangeToOtherPlayerRestriction
        }),
    )
}

pub fn cant_attack_if_attacked_during_controllers_last_turn(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    previous_controller_turn: Option<crate::state::TurnId>,
) -> Result<bool, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    let Some(last_declared_turn) = state.objects().get(object).and_then(|target| {
        let crate::state::ObjectRole::Permanent(permanent) = &target.role else {
            return None;
        };
        permanent.last_declared_attacker_turn
    }) else {
        return Ok(false);
    };
    Ok(Some(last_declared_turn) == previous_controller_turn
        && rule_contributions(state, catalog, rules, object, &current, |operation| {
            matches!(
                operation,
                StaticOperation::CantAttackIfAttackedDuringControllersLastTurn
            )
        })?
        .into_iter()
        .any(|contribution| {
            contribution.operation == StaticOperation::CantAttackIfAttackedDuringControllersLastTurn
        }))
}

pub fn controller_cannot_cast_spells_with_permanent_type(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    player: PlayerId,
    permanent_type: PermanentType,
) -> Result<bool, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    if current.controller != Some(player) {
        return Ok(false);
    }
    Ok(
        rule_contributions(state, catalog, rules, object, &current, |operation| {
            matches!(
                operation,
                StaticOperation::CantCastSpellsWithPermanentType(_)
            )
        })?
        .into_iter()
        .any(|contribution| {
            contribution.operation
                == StaticOperation::CantCastSpellsWithPermanentType(permanent_type)
        }),
    )
}

/// A block rule over the shared predicate, with the inputs that its source
/// gives now. A source or a host without the number counts as zero (rule
/// 107.2). Work: one read for each input.
fn described_block(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    (source, you): (ObjectId, PlayerId),
    (act, predicate, operands): (
        vizier_rules::ProhibitedAct,
        &vizier_rules::ObjectPredicate,
        &[RuleOperand],
    ),
) -> Result<vizier_content_magic::StaticRestriction, CharacteristicError> {
    let numbers = |object: Option<ObjectId>| -> Result<(i64, i64), CharacteristicError> {
        let Some(object) = object else {
            return Ok((0, 0));
        };
        let current = derive_characteristics_shared(state, catalog, rules, object)?;
        Ok((
            current.power.map_or(0, vizier_core::CheckedI64::get),
            current.toughness.map_or(0, vizier_core::CheckedI64::get),
        ))
    };
    let host = || {
        let game = state.objects().get(source)?.game;
        state.attachment_host(game, source)
    };
    let operands = operands
        .iter()
        .map(|operand| {
            Ok(match operand {
                RuleOperand::Word(word) => BlockOperand::Word(word.clone()),
                RuleOperand::You => BlockOperand::Player(you),
                RuleOperand::SourcePower => BlockOperand::Number(numbers(Some(source))?.0),
                RuleOperand::SourceToughness => BlockOperand::Number(numbers(Some(source))?.1),
                RuleOperand::HostPower => BlockOperand::Number(numbers(host())?.0),
                RuleOperand::HostToughness => BlockOperand::Number(numbers(host())?.1),
                RuleOperand::Number(number) => BlockOperand::Number(*number),
                RuleOperand::Counted { program, register } => BlockOperand::Number(
                    rules
                        .rule_host()
                        .ok_or(CharacteristicError::ConditionProgram)?
                        .count_inline(state, rules, program, *register, source, you)?,
                ),
                // The decoder admits the source in a count rule alone.
                RuleOperand::ChosenPlayer | RuleOperand::Source => {
                    return Err(CharacteristicError::UnknownEffectOperation);
                }
            })
        })
        .collect::<Result<Vec<_>, CharacteristicError>>()?;
    Ok(vizier_content_magic::StaticRestriction::DescribedBlock {
        act,
        predicate: predicate.clone(),
        operands,
    })
}
