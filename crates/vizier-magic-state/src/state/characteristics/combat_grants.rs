//! What the static operations grant a permanent in combat: protection
//! from a source quality, being blockable only by walls, having to be blocked by
//! every able creature, and attacking as though it had haste or no
//! defender. Each reads the static contributions that match the permanent.
//! The defender exception derives it with its static abilities; the others
//! derive it without them.

use vizier_content_magic::{
    ColorSet, DefinitionCatalog, KeptAttachments, ManaColor, ManaKind, RuleOperand,
    StaticOperation, decode_static_operation,
};
use vizier_core::ObjectId;
use vizier_rules::ObjectPredicate;

use super::{
    CharacteristicError, CharacteristicRules, MagicState, derive_characteristics_shared,
    derive_without_static, matching_static_contributions, rule_contributions,
    substitute_static_operation,
};

/// The source quality named by protection; artifact is independent of color.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtectionQuality {
    Color(ManaColor),
    Multicolored,
    Artifacts,
    Instants,
    /// Each source that satisfies the predicate (rule 702.16a).
    Objects(Box<ObjectQuality>),
}

/// An object predicate and the inputs (subtype words and optional source)
/// that its predicate indexes by position.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectQuality {
    pub predicate: ObjectPredicate,
    pub operands: Vec<RuleOperand>,
    /// The player who is "you" in the quality where a resolving spell or
    /// ability fixed that player (rules 109.5 and 611.2c). `None` reads the
    /// controller of the object that has the ability.
    pub you: Option<vizier_core::PlayerId>,
}

fn object_grant(
    predicate: &ObjectPredicate,
    operands: &[RuleOperand],
    source: Option<ObjectId>,
) -> ProtectionGrant {
    ProtectionGrant {
        quality: ProtectionQuality::Objects(Box::new(ObjectQuality {
            predicate: predicate.clone(),
            operands: operands.to_vec(),
            you: None,
        })),
        source,
        source_attachment_exempt: false,
        keeps: None,
    }
}

/// Applies a color word substitution to each color atom of a quality
/// (rule 612.2).
pub(super) fn substitute_quality_color(
    predicate: &mut ObjectPredicate,
    from: ManaColor,
    to: ManaColor,
) {
    match predicate {
        ObjectPredicate::All(members) | ObjectPredicate::Any(members) => {
            for member in members {
                substitute_quality_color(member, from, to);
            }
        }
        ObjectPredicate::Not(member)
        | ObjectPredicate::AttachedTo(member)
        | ObjectPredicate::TargetsPermanent(member)
        | ObjectPredicate::AbilityOf(member)
        | ObjectPredicate::ManaSpentFrom { source: member, .. }
        | ObjectPredicate::SharesWithPresent { member, .. }
        | ObjectPredicate::ExtremeAmongPresent { member, .. } => {
            substitute_quality_color(member, from, to);
        }
        ObjectPredicate::Colors(mask) => {
            if *mask & from.runtime_bit() != 0 {
                *mask = (*mask & !from.runtime_bit()) | to.runtime_bit();
            }
        }
        ObjectPredicate::CardTypes(_)
        | ObjectPredicate::Supertype(_)
        | ObjectPredicate::Subtype(_)
        | ObjectPredicate::Colorless
        | ObjectPredicate::Keyword(_)
        | ObjectPredicate::ControlledBy(_)
        | ObjectPredicate::ControlledByOpponentOf(_)
        | ObjectPredicate::ControlledByMonarch
        | ObjectPredicate::OwnedBy(_)
        | ObjectPredicate::OwnedByOpponentOf(_)
        | ObjectPredicate::SameObject(_)
        | ObjectPredicate::Compare { .. }
        | ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::Modified
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Token
        | ObjectPredicate::Tapped
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        | ObjectPredicate::State(_)
        | ObjectPredicate::ChosenBySource { .. }
        | ObjectPredicate::HasColorInput(_)
        | ObjectPredicate::CardProperty(_)
        | ObjectPredicate::HasCardNameInput(_)
        | ObjectPredicate::HasCardTypeInput(_)
        | ObjectPredicate::KeywordFamily(_)
        | ObjectPredicate::AttackingPlayer { .. }
        | ObjectPredicate::InSet { .. }
        | ObjectPredicate::AttachedToPlayer { .. }
        | ObjectPredicate::HasAttached(_)
        | ObjectPredicate::InBlockWith { .. }
        | ObjectPredicate::ActedWith { .. }
        | ObjectPredicate::CountersPut { .. }
        | ObjectPredicate::SharesWithExiled { .. }
        | ObjectPredicate::PairedWith(_)
        | ObjectPredicate::TargetsPlayer(_)
        | ObjectPredicate::OnStack(_)
        | ObjectPredicate::CastFrom { .. }
        | ObjectPredicate::DamagedThisTurnBy(_)
        | ObjectPredicate::ConvokedSource(_)
        | ObjectPredicate::DamagedPlayerThisTurn(_)
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::HasBasicLandType
        | ObjectPredicate::BlockRelation { .. }
        | ObjectPredicate::Shares { .. }
        | ObjectPredicate::CardName(_)
        | ObjectPredicate::CountsAsNamed(_) => {}
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtectionGrant {
    pub quality: ProtectionQuality,
    pub source: Option<ObjectId>,
    pub source_attachment_exempt: bool,
    /// The attachments that this grant does not remove.
    pub keeps: Option<KeptAttachments>,
}

/// The colors of `object`, or those among the permanents that its controller
/// controls. Work: one derivation, or one for each permanent.
fn shared_colors(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    among_controlled: bool,
) -> Result<ColorSet, CharacteristicError> {
    if among_controlled {
        super::vivid::colors_for_source(state, catalog, rules, object)
    } else {
        Ok(super::derive_characteristics_shared(state, catalog, rules, object)?.colors)
    }
}

/// One grant for each player that a resolving effect fixed, or `grant` as
/// it is where no effect gave the ability.
fn for_each_player(
    grant: ProtectionGrant,
    players: &[vizier_core::PlayerId],
) -> Vec<ProtectionGrant> {
    if players.is_empty() {
        return vec![grant];
    }
    players
        .iter()
        .map(|player| {
            let mut fixed = grant.clone();
            if let ProtectionQuality::Objects(quality) = &mut fixed.quality {
                quality.you = Some(*player);
            }
            fixed
        })
        .collect()
}

fn color_grants(
    colors: ColorSet,
    source: Option<ObjectId>,
) -> impl Iterator<Item = ProtectionGrant> {
    ManaColor::ALL
        .into_iter()
        .filter(move |color| colors.contains(*color))
        .map(move |color| ProtectionGrant {
            quality: ProtectionQuality::Color(color),
            source,
            source_attachment_exempt: false,
            keeps: None,
        })
}

/// The contributions that give the object a protection which it still has.
fn protecting_contributions<'a>(
    query: &mut super::CharacteristicQuery<'a>,
    object: ObjectId,
    current: &super::CurrentCharacteristics,
) -> Result<Vec<super::MatchingStaticContribution<'a>>, CharacteristicError> {
    let mut contributions =
        matching_static_contributions(query.state, query.catalog, query.rules, object, current)?;
    if contributions
        .iter()
        .any(|contribution| gives_protection(&contribution.operation))
    {
        let removal = super::ability_grant::last_removal(query, object, current, &contributions)?;
        // An ability of the object itself has the timestamp of its card and
        // gives nothing once it is lost.
        contributions.retain(|contribution| {
            contribution.source == object
                || removal.is_none_or(|removal| contribution.timestamp >= removal)
        });
    }
    Ok(contributions)
}

/// Whether the operation gives a protection outside the derived abilities.
pub(super) const fn gives_protection(operation: &StaticOperation) -> bool {
    matches!(
        operation,
        StaticOperation::ProtectionFromColor { .. }
            | StaticOperation::ProtectionFromChosenColor { .. }
            | StaticOperation::ProtectionFromMulticolored { .. }
            | StaticOperation::ProtectionFromObjects { .. }
            | StaticOperation::ProtectionFromSharedColors { .. }
            | StaticOperation::GrantKeywordsFromSet { .. }
    )
}

pub fn protection_grants(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<Vec<ProtectionGrant>, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    let mut grants = Vec::new();
    let mut query = super::CharacteristicQuery::reference(state, catalog, rules);
    let contributions = protecting_contributions(&mut query, object, &current)?;
    let lent =
        super::static_borrowed_keywords::protections(&mut query, object, &current, &contributions)?;
    // A static effect can take the ability of the object itself away.
    let held = derive_characteristics_shared(state, catalog, rules, object)?;
    let own = current
        .abilities
        .iter()
        .filter(|id| held.abilities.contains(id));
    for ability_id in own.chain(&lent) {
        let ability = catalog
            .ability(*ability_id)
            .ok_or(CharacteristicError::UnknownAbility)?;
        for restriction in ability
            .programs
            .continuous
            .iter()
            .filter_map(|id| catalog.program(*id))
            .filter_map(|program| vizier_content_magic::decode_static_restriction(program).ok())
        {
            let quality = match restriction {
                vizier_content_magic::StaticRestriction::ProtectionFromArtifacts => {
                    ProtectionQuality::Artifacts
                }
                vizier_content_magic::StaticRestriction::ProtectionFromInstants => {
                    ProtectionQuality::Instants
                }
                _ => continue,
            };
            grants.push(ProtectionGrant {
                quality,
                source: None,
                source_attachment_exempt: false,
                keeps: None,
            });
        }
        if !ability.static_contributions.is_empty() {
            continue;
        }
        for program in ability
            .programs
            .continuous
            .iter()
            .filter_map(|program| catalog.program(*program))
        {
            if let Ok(operation) = decode_static_operation(program).map(|operation| {
                substitute_static_operation(operation, &current.text_substitutions)
            }) {
                if let StaticOperation::ProtectionFromObjects { quality, operands } = &operation {
                    let grant = object_grant(quality, operands, Some(object));
                    let players = if operands.contains(&RuleOperand::You) {
                        super::granting_players(state, rules, object, *ability_id)?
                    } else {
                        Vec::new()
                    };
                    grants.extend(for_each_player(grant, &players));
                }
                let (color, source_attachment_exempt) = match operation {
                    StaticOperation::ProtectionFromColor {
                        color,
                        source_attachment_exempt,
                    } => (Some(color), source_attachment_exempt),
                    StaticOperation::ProtectionFromChosenColor {
                        source_attachment_exempt,
                    } => (
                        super::chosen_color(state, object, 0),
                        source_attachment_exempt,
                    ),
                    _ => (None, false),
                };
                if let Some(color) = color {
                    grants.push(ProtectionGrant {
                        quality: ProtectionQuality::Color(color),
                        source: None,
                        source_attachment_exempt,
                        keeps: None,
                    });
                }
            }
            if let Ok(StaticOperation::ProtectionFromSharedColors { among_controlled }) =
                decode_static_operation(program)
            {
                let colors = shared_colors(state, catalog, rules, object, among_controlled)?;
                grants.extend(color_grants(colors, None));
            }
            if let Ok(StaticOperation::ProtectionFromMulticolored { .. }) =
                decode_static_operation(program)
            {
                grants.push(ProtectionGrant {
                    quality: ProtectionQuality::Multicolored,
                    source: None,
                    source_attachment_exempt: false,
                    keeps: None,
                });
            }
        }
    }
    let mut kept = Vec::new();
    for contribution in contributions {
        if let StaticOperation::ProtectionKeepsAttachments(attachments) = contribution.operation
            && contribution.condition_holds(&mut query)?
        {
            kept.push((contribution.source, attachments));
        }
        // A guarded protection asks its guard at each read (rule 611.3a).
        if !matches!(
            contribution.operation,
            StaticOperation::ProtectionFromColor { .. }
                | StaticOperation::ProtectionFromChosenColor { .. }
                | StaticOperation::ProtectionFromMulticolored { .. }
                | StaticOperation::ProtectionFromObjects { .. }
                | StaticOperation::ProtectionFromSharedColors { .. }
        ) || !contribution.condition_holds(&mut query)?
        {
            continue;
        }
        if let StaticOperation::ProtectionFromSharedColors { among_controlled } =
            contribution.operation
        {
            let of = if among_controlled {
                contribution.source
            } else {
                object
            };
            let colors = shared_colors(state, catalog, rules, of, among_controlled)?;
            grants.extend(color_grants(colors, Some(contribution.source)));
        }
        if let StaticOperation::ProtectionFromObjects { quality, operands } =
            &contribution.operation
        {
            grants.push(object_grant(quality, operands, Some(contribution.source)));
        }
        let (color, source_attachment_exempt) = match contribution.operation {
            StaticOperation::ProtectionFromColor {
                color,
                source_attachment_exempt,
            } => (Some(color), source_attachment_exempt),
            StaticOperation::ProtectionFromChosenColor {
                source_attachment_exempt,
            } => (
                super::chosen_color(state, contribution.source, 0),
                source_attachment_exempt,
            ),
            _ => (None, false),
        };
        if let Some(color) = color {
            grants.push(ProtectionGrant {
                quality: ProtectionQuality::Color(color),
                source: Some(contribution.source),
                source_attachment_exempt,
                keeps: None,
            });
        }
        if let StaticOperation::ProtectionFromMulticolored {
            source_attachment_exempt,
        } = contribution.operation
        {
            grants.push(ProtectionGrant {
                quality: ProtectionQuality::Multicolored,
                source: Some(contribution.source),
                source_attachment_exempt,
                keeps: None,
            });
        }
    }
    if !state.effects().is_empty() {
        for (_, effect) in state.effects().iter() {
            let crate::state::EffectKind::Query(query) = &effect.kind else {
                continue;
            };
            if query.kind != crate::state::RuleQueryKind::Permission
                || query.query != crate::state::CAPTURED_COLOR_PROTECTION
                || effect.game
                    != state
                        .objects()
                        .get(object)
                        .ok_or(CharacteristicError::UnknownObject)?
                        .game
                || !super::duration_active(state, &effect.duration)
            {
                continue;
            }
            let [
                crate::state::TypedValue::Object(crate::state::ObjectReference::Live(target)),
                crate::state::TypedValue::Integer(mask),
            ] = effect.captured.as_slice()
            else {
                continue;
            };
            if *target != object
                || !super::ability_grant::survives(
                    &mut super::CharacteristicQuery::reference(state, catalog, rules),
                    object,
                    &current,
                    effect.created_at,
                )?
            {
                continue;
            }
            for color in ManaColor::ALL {
                if mask.get() & (1 << (color as u8)) != 0 {
                    grants.push(ProtectionGrant {
                        quality: ProtectionQuality::Color(color),
                        source: None,
                        source_attachment_exempt: false,
                        keeps: None,
                    });
                }
            }
        }
    }
    for grant in &mut grants {
        grant.keeps = kept
            .iter()
            .find_map(|(source, kept)| (grant.source == Some(*source)).then_some(*kept));
    }
    Ok(grants)
}

pub fn can_block_any_number(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<bool, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        rule_contributions(state, catalog, rules, object, &current, |operation| {
            matches!(operation, StaticOperation::CanBlockAnyNumber)
        })?
        .into_iter()
        .any(|contribution| contribution.operation == StaticOperation::CanBlockAnyNumber),
    )
}

pub fn blockable_only_by_walls(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<bool, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        rule_contributions(state, catalog, rules, object, &current, |operation| {
            matches!(operation, StaticOperation::BlockableOnlyByWalls)
        })?
        .into_iter()
        .any(|contribution| contribution.operation == StaticOperation::BlockableOnlyByWalls),
    )
}

pub fn blockable_only_by_permanent_types_or_color(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<Vec<(Vec<vizier_content_magic::PermanentType>, ManaColor)>, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        rule_contributions(state, catalog, rules, object, &current, |operation| {
            matches!(
                operation,
                StaticOperation::BlockableOnlyByPermanentTypesOrColor { .. }
            )
        })?
        .into_iter()
        .filter_map(|contribution| match contribution.operation {
            StaticOperation::BlockableOnlyByPermanentTypesOrColor {
                permanent_types,
                color,
            } => Some((permanent_types, color)),
            _ => None,
        })
        .collect(),
    )
}

pub fn land_mana_productions(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<Vec<ManaKind>, CharacteristicError> {
    land_mana_changes(state, catalog, rules, object).map(|(kinds, _)| kinds)
}

/// Possible final types and whether any rule also replaces the whole amount.
pub fn land_mana_changes(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<(Vec<ManaKind>, bool), CharacteristicError> {
    let game = state
        .objects()
        .get(object)
        .ok_or(CharacteristicError::UnknownObject)?
        .game;
    if state
        .static_contribution_source_candidates(
            game,
            catalog,
            rules,
            crate::state::StaticContributionSourceScope::LandManaProduction,
        )?
        .is_empty()
    {
        return Ok((Vec::new(), false));
    }
    let current = derive_without_static(state, catalog, rules, object)?;
    let mut kinds = Vec::new();
    let mut whole = false;
    for contribution in rule_contributions(state, catalog, rules, object, &current, |operation| {
        matches!(
            operation,
            StaticOperation::LandManaProduction(_) | StaticOperation::LandTapManaUnit(_)
        )
    })? {
        let kind = match contribution.operation {
            StaticOperation::LandManaProduction(kind) => kind,
            StaticOperation::LandTapManaUnit(kind) => {
                whole = true;
                kind
            }
            _ => continue,
        };
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    Ok((kinds, whole))
}

/// How many times as much mana `object` produces when it is tapped for it.
/// Every applicable rule applies once, so their factors multiply (rule
/// 614.5).
pub fn mana_multiplier(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<i64, CharacteristicError> {
    let mut product = 1_i64;
    mana_multiplier_factors(state, catalog, rules, object, |factor| {
        product = product.saturating_mul(i64::from(factor));
    })?;
    Ok(product)
}

/// Visit each matching multiplier once. A replacement of the entire amount
/// can be ordered before, between, or after them (rules 614.5 and 616.1).
pub fn mana_multiplier_factors(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    mut visit: impl FnMut(u8),
) -> Result<(), CharacteristicError> {
    let game = state
        .objects()
        .get(object)
        .ok_or(CharacteristicError::UnknownObject)?
        .game;
    if state
        .static_contribution_source_candidates(
            game,
            catalog,
            rules,
            crate::state::StaticContributionSourceScope::LandManaProduction,
        )?
        .is_empty()
    {
        return Ok(());
    }
    let current = derive_without_static(state, catalog, rules, object)?;
    for contribution in rule_contributions(state, catalog, rules, object, &current, |operation| {
        matches!(operation, StaticOperation::ManaMultiplier(_))
    })? {
        if let StaticOperation::ManaMultiplier(factor) = contribution.operation {
            visit(factor);
        }
    }
    Ok(())
}

pub fn must_be_blocked_by_all_able(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<bool, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        rule_contributions(state, catalog, rules, object, &current, |operation| {
            matches!(operation, StaticOperation::MustBeBlockedByAllAble)
        })?
        .into_iter()
        .any(|contribution| contribution.operation == StaticOperation::MustBeBlockedByAllAble),
    )
}

pub fn must_be_blocked_by_all_flying(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<bool, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    Ok(
        rule_contributions(state, catalog, rules, object, &current, |operation| {
            matches!(operation, StaticOperation::MustBeBlockedByAllFlying)
        })?
        .into_iter()
        .any(|contribution| contribution.operation == StaticOperation::MustBeBlockedByAllFlying),
    )
}

/// Whether a static ability states this requirement of `object` now. A
/// requirement under a condition asks its guard at each declaration (rule
/// 611.3a).
pub fn can_attack_as_though_no_defender(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<bool, CharacteristicError> {
    // A rule applies after every layer (rule 613.11), so a group reads the
    // keywords, power and toughness that static abilities give.
    let current = derive_characteristics_shared(state, catalog, rules, object)?;
    let mut query = super::CharacteristicQuery::reference(state, catalog, rules);
    for contribution in matching_static_contributions(state, catalog, rules, object, &current)? {
        // The exception keeps its guard. Ask it at this declaration.
        if contribution.operation == StaticOperation::CanAttackAsThoughNoDefender
            && contribution.condition_holds(&mut query)?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn can_attack_as_though_haste(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
) -> Result<bool, CharacteristicError> {
    let current = derive_without_static(state, catalog, rules, object)?;
    let entered_this_turn = state
        .objects()
        .get(object)
        .is_some_and(|value| super::object_state::entered_this_turn(state, value));
    Ok(
        rule_contributions(state, catalog, rules, object, &current, |operation| {
            matches!(
                operation,
                StaticOperation::CanAttackAsThoughHaste
                    | StaticOperation::CanAttackAsThoughHasteUnlessEnteredThisTurn
            )
        })?
        .into_iter()
        .any(|contribution| match contribution.operation {
            StaticOperation::CanAttackAsThoughHaste => true,
            StaticOperation::CanAttackAsThoughHasteUnlessEnteredThisTurn => !entered_this_turn,
            _ => false,
        }),
    )
}
