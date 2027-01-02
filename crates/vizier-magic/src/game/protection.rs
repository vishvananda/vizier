#[cfg(test)]
#[path = "protection_quality_tests.rs"]
pub(super) mod tests;

use std::collections::{BTreeMap, btree_map::Entry};

use vizier_content_magic::{
    ColorSet, KeptAttachments, RegionCardType, RuleOperand, Supertype, TokenDefinition,
};
use vizier_core::ObjectId;
use vizier_rules::{ObjectNumber, ObjectPredicate, SharedQuality, StackFact};

use super::evaluator::{
    ChosenQuality, PredicateInput, QualityValue, RuntimeQueries, predicate_holds,
};
use super::{EngineFault, query::RulesQuery};
use crate::CardPack;
use crate::state::{
    CharacteristicRules, DamageEvent, DamageRecipient, MagicState, ObjectQuality, ObjectReference,
    ObjectRole, RelationEndpoint, RelationKind, Representation, derive_characteristics_shared,
    derive_controller,
};

/// The source a protection quality reads.
#[derive(Clone, Copy)]
pub(super) enum ProtectionSource<'a> {
    Object(&'a ObjectReference),
    /// The card or spell that a player casts as its targets are chosen
    /// (rule 601.2c): it is a spell there, whatever zone still holds it.
    Announced(&'a ObjectReference),
    /// An Aura token that is not created yet.
    Token(&'a TokenDefinition, vizier_core::PlayerId),
}

/// Answers whether the source of one test has an object quality.
type ObjectQualityTest<'a> =
    &'a dyn Fn(&ObjectQuality, Option<ObjectId>) -> Result<bool, EngineFault>;

pub(super) fn protected_from_source(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    target: ObjectId,
    source: &ObjectReference,
) -> Result<bool, EngineFault> {
    if state
        .objects()
        .get(target)
        .is_none_or(|object| !matches!(object.role, ObjectRole::Permanent(_)))
    {
        return Ok(false);
    }
    protection_matches_source(state, pack, rules, target, source, None)
}

/// As `protected_from_source`, for a spell that is being announced.
pub(super) fn protected_from_announced_spell(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    target: ObjectId,
    colors: Option<ColorSet>,
    source: &ObjectReference,
) -> Result<bool, EngineFault> {
    let colors = match colors {
        Some(colors) => colors,
        None => reference_colors(state, pack, rules, source)?,
    };
    protected_from_qualities(
        state,
        pack,
        rules,
        target,
        colors,
        ProtectionSource::Announced(source),
    )
}

#[derive(Clone, Copy, Default)]
pub(super) struct ProtectionSourceTypes {
    pub artifact: bool,
    pub instant: bool,
}

pub(super) fn protected_from_qualities(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    target: ObjectId,
    colors: ColorSet,
    source: ProtectionSource<'_>,
) -> Result<bool, EngineFault> {
    if state
        .objects()
        .get(target)
        .is_none_or(|object| !matches!(object.role, ObjectRole::Permanent(_)))
    {
        return Ok(false);
    }
    let grants = crate::state::protection_grants(state, pack.catalog(), rules, target)
        .map_err(|_| EngineFault::Characteristics)?;
    if grants.is_empty() {
        return Ok(false);
    }
    let source_types = match source {
        ProtectionSource::Object(source) | ProtectionSource::Announced(source) => {
            reference_protection_types(state, pack, rules, source)?
        }
        ProtectionSource::Token(token, _) => ProtectionSourceTypes {
            artifact: pack
                .catalog()
                .registries
                .card_types
                .id_for("Artifact")
                .is_some_and(|id| token.type_line.card_types.contains(&id)),
            instant: false,
        },
    };
    protection_matches_typed(
        &grants,
        colors,
        source_types,
        None,
        &|quality, grant_source| match source {
            ProtectionSource::Object(source) => object_quality_holds(
                RulesQuery::new(state, pack, rules),
                source,
                quality,
                grant_source,
                colors,
            ),
            ProtectionSource::Announced(source) => announced_quality_holds(
                RulesQuery::new(state, pack, rules),
                source,
                quality,
                grant_source,
                colors,
            ),
            ProtectionSource::Token(token, creator) => token_quality_holds(
                RulesQuery::new(state, pack, rules),
                (token, creator),
                quality,
                grant_source,
            ),
        },
    )
}

pub(super) fn protection_prevents_attachment(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    target: ObjectId,
    aura: ObjectId,
) -> Result<bool, EngineFault> {
    protection_matches_source(
        state,
        pack,
        rules,
        target,
        &ObjectReference::Live(aura),
        Some(aura),
    )
}

/// Whether the protection from `grant` leaves `attachment` on `target`
/// (rules 702.16n and 702.16p). Another instance of protection from the same
/// quality has its own grant and answers for itself.
fn kept_attachment(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    target: ObjectId,
    attachment: ObjectId,
    grant: &crate::state::ProtectionGrant,
) -> Result<bool, EngineFault> {
    let Some(kept) = grant.keeps else {
        return Ok(false);
    };
    if kept == KeptAttachments::GrantingAura {
        return Ok(grant.source == Some(attachment));
    }
    // Only what is attached already stays: nothing with the quality becomes
    // attached (rule 702.16c).
    if !crate::state::relation_snapshots(state, target)
        .into_iter()
        .any(|relation| {
            relation.kind == RelationKind::Attachment
                && relation.from == RelationEndpoint::Object(attachment)
                && relation.to == RelationEndpoint::Object(target)
        })
    {
        return Ok(false);
    }
    let current = derive_characteristics_shared(state, pack.catalog(), rules, attachment)
        .map_err(|_| EngineFault::Characteristics)?;
    let has = |name: &str| {
        pack.catalog()
            .registries
            .subtypes
            .id_for(name)
            .is_some_and(|id| current.type_line.subtypes.contains(&id))
    };
    Ok(match kept {
        KeptAttachments::GrantingAura => false,
        KeptAttachments::Auras => has("Aura"),
        KeptAttachments::ControllersAurasAndEquipment => {
            let Some(source) = grant.source else {
                return Ok(false);
            };
            let controller = |object| {
                derive_controller(state, pack.catalog(), rules, object)
                    .map_err(|_| EngineFault::Characteristics)
            };
            (has("Aura") || has("Equipment")) && controller(attachment)? == controller(source)?
        }
    })
}

/// Whether `target` is protected from `source` as a source of damage.
fn protected_from_damage_source(
    query: RulesQuery<'_>,
    state: &MagicState,
    target: ObjectId,
    source: &ObjectReference,
) -> Result<bool, EngineFault> {
    if state
        .objects()
        .get(target)
        .is_none_or(|object| !matches!(object.role, ObjectRole::Permanent(_)))
    {
        return Ok(false);
    }
    let grants = crate::state::protection_grants(
        state,
        query.pack.catalog(),
        query.characteristic_rules,
        target,
    )
    .map_err(|_| EngineFault::Characteristics)?;
    if grants.is_empty() {
        return Ok(false);
    }
    let colors = query.damage_source_colors(source)?;
    protection_matches_typed(
        &grants,
        colors,
        reference_protection_types(state, query.pack, query.characteristic_rules, source)?,
        None,
        &|quality, grant_source| object_quality_holds(query, source, quality, grant_source, colors),
    )
}

fn protection_matches_source(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    target: ObjectId,
    source: &ObjectReference,
    attachment_source: Option<ObjectId>,
) -> Result<bool, EngineFault> {
    let mut grants = crate::state::protection_grants(state, pack.catalog(), rules, target)
        .map_err(|_| EngineFault::Characteristics)?;
    if let Some(attachment) = attachment_source {
        let mut removing = Vec::with_capacity(grants.len());
        for grant in grants {
            if !kept_attachment(state, pack, rules, target, attachment, &grant)? {
                removing.push(grant);
            }
        }
        grants = removing;
    }
    if grants.is_empty() {
        return Ok(false);
    }
    let colors = reference_colors(state, pack, rules, source)?;
    protection_matches_typed(
        &grants,
        colors,
        reference_protection_types(state, pack, rules, source)?,
        attachment_source,
        &|quality, grant_source| {
            object_quality_holds(
                RulesQuery::new(state, pack, rules),
                source,
                quality,
                grant_source,
                colors,
            )
        },
    )
}

/// Whether any of `grants` protects from a source of `source_colors`, an
/// attachment from `attachment_source` exempted where the grant says so.
pub(super) fn protection_matches(
    grants: &[crate::state::ProtectionGrant],
    source_colors: ColorSet,
    source_is_artifact: bool,
    attachment_source: Option<ObjectId>,
    object: ObjectQualityTest<'_>,
) -> Result<bool, EngineFault> {
    // The combat-blocking source is a permanent, not an instant. This
    // wrapper also preserves the existing artifact and color unit checks.
    protection_matches_typed(
        grants,
        source_colors,
        ProtectionSourceTypes {
            artifact: source_is_artifact,
            instant: false,
        },
        attachment_source,
        object,
    )
}

/// The one place that matches a grant to a source. Damage, attachment,
/// blocking and targeting each reach it (rules 702.16b to 702.16f). One
/// test runs for each grant until one matches.
fn protection_matches_typed(
    grants: &[crate::state::ProtectionGrant],
    source_colors: ColorSet,
    source_types: ProtectionSourceTypes,
    attachment_source: Option<ObjectId>,
    object: ObjectQualityTest<'_>,
) -> Result<bool, EngineFault> {
    for grant in grants {
        if grant.source_attachment_exempt && grant.source == attachment_source {
            continue;
        }
        let matched = match &grant.quality {
            crate::state::ProtectionQuality::Color(color) => source_colors.contains(*color),
            crate::state::ProtectionQuality::Multicolored => source_colors.bits().count_ones() >= 2,
            crate::state::ProtectionQuality::Artifacts => source_types.artifact,
            crate::state::ProtectionQuality::Instants => source_types.instant,
            crate::state::ProtectionQuality::Objects(quality) => object(quality, grant.source)?,
        };
        if matched {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether the object that has a source's characteristics satisfies
/// `quality` (rule 702.16b). An ability has its source's, and a source that
/// left its zone answers from its last known information (rule 608.2h).
pub(super) fn object_quality_holds(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    quality: &ObjectQuality,
    grant_source: Option<ObjectId>,
    colors: ColorSet,
) -> Result<bool, EngineFault> {
    source_quality_holds(query, source, quality, grant_source, (colors, false))
}

fn announced_quality_holds(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    quality: &ObjectQuality,
    grant_source: Option<ObjectId>,
    colors: ColorSet,
) -> Result<bool, EngineFault> {
    source_quality_holds(query, source, quality, grant_source, (colors, true))
}

fn source_quality_holds(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    quality: &ObjectQuality,
    grant_source: Option<ObjectId>,
    (colors, announced): (ColorSet, bool),
) -> Result<bool, EngineFault> {
    let (source, role) = query.damage_source_reference(source)?;
    let you = quality_player(query, quality, grant_source);
    // "The chosen player" is the one chosen for the object with the ability.
    // Without a choice no source is that player's (rule 607.2d).
    let chosen = quality
        .operands
        .contains(&RuleOperand::ChosenPlayer)
        .then(|| grant_source.and_then(|bearer| query.chosen_player(bearer)));
    if chosen == Some(None) {
        return Ok(false);
    }
    let chosen = chosen.flatten();
    if matches!(role, ObjectRole::Emblem { .. }) {
        // No type, supertype, subtype or token status, and mana value 0.
        return quality_holds(&quality.predicate, colors, &|atom| {
            if matches!(atom, ObjectPredicate::ControlledBy(_)) {
                return Ok(chosen.is_some() && query.object_controller(&source) == chosen);
            }
            if matches!(atom, ObjectPredicate::ControlledByOpponentOf(_)) {
                return opposed(query, you, query.object_controller(&source));
            }
            Ok(matches!(
                atom,
                ObjectPredicate::Compare {
                    number: ObjectNumber::ManaValue,
                    comparison,
                    value,
                } if comparison.holds(0, *value)
            ))
        });
    }
    let bearer = grant_source.map(ObjectReference::Live);
    let inputs = quality
        .operands
        .iter()
        .map(|operand| match operand {
            RuleOperand::Word(word) => Ok(PredicateInput::SubtypeName(word)),
            RuleOperand::Source => bearer
                .as_ref()
                .map(PredicateInput::Object)
                .ok_or(EngineFault::AbilityDefinition),
            RuleOperand::You => you
                .map(PredicateInput::Player)
                .ok_or(EngineFault::AbilityDefinition),
            RuleOperand::ChosenPlayer => chosen
                .map(PredicateInput::Player)
                .ok_or(EngineFault::AbilityDefinition),
            RuleOperand::SourcePower
            | RuleOperand::SourceToughness
            | RuleOperand::HostPower
            | RuleOperand::HostToughness
            | RuleOperand::Number(_)
            | RuleOperand::Counted { .. } => Err(EngineFault::AbilityDefinition),
        })
        .collect::<Result<Vec<_>, _>>()?;
    quality_holds(&quality.predicate, colors, &|atom| {
        if matches!(atom, ObjectPredicate::ControlledBy(_)) {
            let player = query
                .object_controller(&source)
                .or_else(|| query.object_owner(&source));
            return Ok(chosen.is_some() && player == chosen);
        }
        // A source that no player controls counts for its owner (rule
        // 702.16k).
        if matches!(atom, ObjectPredicate::ControlledByOpponentOf(_)) {
            let player = query
                .object_controller(&source)
                .or_else(|| query.object_owner(&source));
            return opposed(query, you, player);
        }
        // "Protection from instant spells": an ability has no such source
        // but a spell on the stack.
        if matches!(atom, ObjectPredicate::OnStack(StackFact::Spell)) {
            return Ok(announced || matches!(role, ObjectRole::Spell(_)));
        }
        predicate_holds(&query, &source, atom, &inputs, &[])
            .map_err(|_| EngineFault::Characteristics)
    })
}

/// "You" in a quality (rule 109.5): the player a resolving effect fixed, or
/// the controller of the object with the ability.
fn quality_player(
    query: RulesQuery<'_>,
    quality: &ObjectQuality,
    bearer: Option<ObjectId>,
) -> Option<vizier_core::PlayerId> {
    quality
        .you
        .or_else(|| bearer.and_then(|bearer| query.controller(bearer)))
}

/// Whether `other` is an opponent of the player of a protection.
fn opposed(
    query: RulesQuery<'_>,
    you: Option<vizier_core::PlayerId>,
    other: Option<vizier_core::PlayerId>,
) -> Result<bool, EngineFault> {
    you.zip(other)
        .map(|(you, other)| query.players_are_opponents(you, other))
        .ok_or(EngineFault::AbilityDefinition)
}

/// A token definition's answer, for an Aura token that attaches as it is
/// created and so has no object yet.
fn token_quality_holds(
    query: RulesQuery<'_>,
    (token, creator): (&TokenDefinition, vizier_core::PlayerId),
    quality: &ObjectQuality,
    grant_source: Option<ObjectId>,
) -> Result<bool, EngineFault> {
    let pack = query.pack;
    let catalog = pack.catalog();
    quality_holds(&quality.predicate, token.colors, &|atom| match atom {
        ObjectPredicate::ChosenBySource { kind, .. } => {
            token_has_chosen(query, token, grant_source, *kind)
        }
        ObjectPredicate::CardTypes(mask) => Ok(RegionCardType::ALL
            .into_iter()
            .filter(|kind| kind.runtime_bit() & mask != 0)
            .filter_map(|kind| pack.region_card_type_id(kind))
            .any(|id| token.type_line.card_types.contains(&id))),
        ObjectPredicate::Supertype(tag) => Supertype::from_runtime_tag(*tag)
            .map(|supertype| {
                catalog
                    .registries
                    .supertypes
                    .id_for(supertype.oracle_name())
                    .is_some_and(|id| token.type_line.supertypes.contains(&id))
            })
            .ok_or(EngineFault::AbilityDefinition),
        ObjectPredicate::Subtype(input) => match quality.operands.get(usize::from(*input)) {
            Some(RuleOperand::Word(word)) => Ok(catalog
                .registries
                .subtypes
                .id_for(word)
                .is_some_and(|id| token.type_line.subtypes.contains(&id))),
            Some(
                RuleOperand::You
                | RuleOperand::Source
                | RuleOperand::ChosenPlayer
                | RuleOperand::SourcePower
                | RuleOperand::SourceToughness
                | RuleOperand::HostPower
                | RuleOperand::HostToughness
                | RuleOperand::Number(_)
                | RuleOperand::Counted { .. },
            )
            | None => Err(EngineFault::AbilityDefinition),
        },
        ObjectPredicate::SharesWithExiled {
            quality: shared,
            input,
        } => {
            if !matches!(
                quality.operands.get(usize::from(*input)),
                Some(RuleOperand::Source)
            ) {
                return Err(EngineFault::AbilityDefinition);
            }
            let Some(bearer) = grant_source.map(ObjectReference::Live) else {
                return Err(EngineFault::AbilityDefinition);
            };
            token_shares_with_exiled(query, token, *shared, &bearer)
        }
        // A token that is created is a permanent.
        ObjectPredicate::Token
        | ObjectPredicate::State(vizier_rules::ObjectStateFact::OnBattlefield) => Ok(true),
        ObjectPredicate::ControlledBy(_) => {
            Ok(grant_source.and_then(|bearer| query.chosen_player(bearer)) == Some(creator))
        }
        ObjectPredicate::ControlledByOpponentOf(_) => opposed(
            query,
            quality_player(query, quality, grant_source),
            Some(creator),
        ),
        // A token that is not created yet has no designation and no counter.
        ObjectPredicate::State(vizier_rules::ObjectStateFact::RingBearer)
        | ObjectPredicate::CounterCount { kind: Some(_), .. }
        // A token that is created is no spell.
        | ObjectPredicate::OnStack(StackFact::Spell) => Ok(false),
        ObjectPredicate::Compare {
            number: ObjectNumber::ManaValue,
            comparison,
            value,
        } => catalog
            .cost_mana_value(token.mana_cost, 0)
            .map(|mana_value| comparison.holds(mana_value, *value))
            .ok_or(EngineFault::AbilityDefinition),
        ObjectPredicate::All(_)
        | ObjectPredicate::Any(_)
        | ObjectPredicate::Not(_)
        | ObjectPredicate::Colors(_)
        | ObjectPredicate::Colorless
        | ObjectPredicate::Compare { .. }
        | ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::Keyword(_)
        | ObjectPredicate::OwnedBy(_)
        | ObjectPredicate::OwnedByOpponentOf(_)
        | ObjectPredicate::SameObject(_)
        | ObjectPredicate::Modified
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Tapped
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        | ObjectPredicate::State(_)
        | ObjectPredicate::HasColorInput(_)
        | ObjectPredicate::CardProperty(_)
        | ObjectPredicate::HasCardNameInput(_)
        | ObjectPredicate::HasCardTypeInput(_)
        | ObjectPredicate::AttachedTo(_)
        | ObjectPredicate::KeywordFamily(_)
        | ObjectPredicate::AttackingPlayer { .. }
        | ObjectPredicate::InSet { .. }
        | ObjectPredicate::AttachedToPlayer { .. }
        | ObjectPredicate::HasAttached(_)
        | ObjectPredicate::InBlockWith { .. }
        | ObjectPredicate::ActedWith { .. }
        | ObjectPredicate::CountersPut { .. }
        | ObjectPredicate::PairedWith(_)
        | ObjectPredicate::TargetsPermanent(_)
        | ObjectPredicate::TargetsPlayer(_)
        | ObjectPredicate::OnStack(_)
        | ObjectPredicate::AbilityOf(_)
        | ObjectPredicate::CastFrom { .. }
        | ObjectPredicate::DamagedThisTurnBy(_)
        | ObjectPredicate::ConvokedSource(_)
        | ObjectPredicate::DamagedPlayerThisTurn(_)
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::HasBasicLandType
        | ObjectPredicate::BlockRelation { .. }
        | ObjectPredicate::Shares { .. }
        | ObjectPredicate::CardName(_)
        | ObjectPredicate::SharesWithPresent { .. }
        | ObjectPredicate::ExtremeAmongPresent { .. }
        | ObjectPredicate::CountsAsNamed(_)
        | ObjectPredicate::ControlledByMonarch
        | ObjectPredicate::ManaSpentFrom { .. } => Err(EngineFault::AbilityDefinition),
    })
}

/// Whether an Aura token has the quality that the bearer chose. A bearer
/// without a recorded choice matches nothing.
fn token_has_chosen(
    query: RulesQuery<'_>,
    token: &TokenDefinition,
    bearer: Option<ObjectId>,
    kind: vizier_rules::EntryValueKind,
) -> Result<bool, EngineFault> {
    let bearer = ObjectReference::Live(bearer.ok_or(EngineFault::AbilityDefinition)?);
    let pack = query.pack;
    let registries = &pack.catalog().registries;
    let chosen = query
        .chosen_quality(&bearer, kind)
        .map_err(|_| EngineFault::Characteristics)?;
    Ok(match chosen {
        None => false,
        Some(ChosenQuality::Color(color)) => token.colors.contains(color),
        Some(ChosenQuality::CreatureType(subtype)) => token.type_line.subtypes.contains(&subtype),
        Some(ChosenQuality::BasicLandType(land)) => registries
            .subtypes
            .id_for(land.oracle_name())
            .is_some_and(|id| token.type_line.subtypes.contains(&id)),
        Some(ChosenQuality::CardType(card_type)) => pack
            .region_card_type_id(card_type)
            .is_some_and(|id| token.type_line.card_types.contains(&id)),
        Some(ChosenQuality::CardName(name)) => token.name == name,
        // A token that copies no card has mana value 0 (rule 202.3).
        Some(ChosenQuality::ManaValueParity(remainder)) => remainder == 0,
    })
}

/// Combines the atoms of a quality. Color atoms read `colors`, the colors
/// that the fixed color qualities read of this source.
fn quality_holds(
    predicate: &ObjectPredicate,
    colors: ColorSet,
    atom: &dyn Fn(&ObjectPredicate) -> Result<bool, EngineFault>,
) -> Result<bool, EngineFault> {
    Ok(match predicate {
        ObjectPredicate::All(members) => {
            for member in members {
                if !quality_holds(member, colors, atom)? {
                    return Ok(false);
                }
            }
            true
        }
        ObjectPredicate::Any(members) => {
            for member in members {
                if quality_holds(member, colors, atom)? {
                    return Ok(true);
                }
            }
            false
        }
        ObjectPredicate::Not(member) => !quality_holds(member, colors, atom)?,
        ObjectPredicate::Colors(mask) => colors.bits() & mask != 0,
        ObjectPredicate::Colorless => colors.bits() == 0,
        ObjectPredicate::Compare {
            number,
            comparison,
            value,
        } => match number {
            ObjectNumber::ManaValue => atom(predicate)?,
            ObjectNumber::ColorCount => {
                comparison.holds(i64::from(colors.bits().count_ones()), *value)
            }
            ObjectNumber::Power
            | ObjectNumber::Toughness
            | ObjectNumber::PowerPlusToughness
            | ObjectNumber::BasePower
            | ObjectNumber::BaseToughness
            | ObjectNumber::CommandZoneCasts
            | ObjectNumber::CastPositionThisTurn
            | ObjectNumber::ControllerGraveyardCardCount
            | ObjectNumber::ToxicValue => return Err(EngineFault::AbilityDefinition),
        },
        ObjectPredicate::CardTypes(_)
        | ObjectPredicate::OnStack(StackFact::Spell)
        | ObjectPredicate::Supertype(_)
        | ObjectPredicate::Subtype(_)
        | ObjectPredicate::Token
        | ObjectPredicate::State(
            vizier_rules::ObjectStateFact::RingBearer
            | vizier_rules::ObjectStateFact::OnBattlefield,
        )
        | ObjectPredicate::CounterCount { kind: Some(_), .. }
        | ObjectPredicate::SharesWithExiled { .. }
        | ObjectPredicate::SharesWithPresent { .. }
        | ObjectPredicate::ExtremeAmongPresent { .. }
        | ObjectPredicate::ControlledBy(_)
        | ObjectPredicate::ControlledByOpponentOf(_)
        | ObjectPredicate::ChosenBySource { .. } => atom(predicate)?,
        ObjectPredicate::CompareInput { .. }
        | ObjectPredicate::ParityInput { .. }
        | ObjectPredicate::Keyword(_)
        | ObjectPredicate::OwnedBy(_)
        | ObjectPredicate::OwnedByOpponentOf(_)
        | ObjectPredicate::SameObject(_)
        | ObjectPredicate::Modified
        | ObjectPredicate::HasCounter
        | ObjectPredicate::CounterCount { .. }
        | ObjectPredicate::Tapped
        | ObjectPredicate::Attacking
        | ObjectPredicate::Blocking
        | ObjectPredicate::State(_)
        | ObjectPredicate::HasColorInput(_)
        | ObjectPredicate::CardProperty(_)
        | ObjectPredicate::HasCardNameInput(_)
        | ObjectPredicate::HasCardTypeInput(_)
        | ObjectPredicate::AttachedTo(_)
        | ObjectPredicate::KeywordFamily(_)
        | ObjectPredicate::AttackingPlayer { .. }
        | ObjectPredicate::InSet { .. }
        | ObjectPredicate::AttachedToPlayer { .. }
        | ObjectPredicate::HasAttached(_)
        | ObjectPredicate::InBlockWith { .. }
        | ObjectPredicate::ActedWith { .. }
        | ObjectPredicate::CountersPut { .. }
        | ObjectPredicate::PairedWith(_)
        | ObjectPredicate::TargetsPermanent(_)
        | ObjectPredicate::TargetsPlayer(_)
        | ObjectPredicate::OnStack(_)
        | ObjectPredicate::AbilityOf(_)
        | ObjectPredicate::CastFrom { .. }
        | ObjectPredicate::DamagedThisTurnBy(_)
        | ObjectPredicate::ConvokedSource(_)
        | ObjectPredicate::DamagedPlayerThisTurn(_)
        | ObjectPredicate::NonManaActivatedAbility
        | ObjectPredicate::HasBasicLandType
        | ObjectPredicate::BlockRelation { .. }
        | ObjectPredicate::Shares { .. }
        | ObjectPredicate::ManaSpentFrom { .. }
        | ObjectPredicate::CardName(_)
        | ObjectPredicate::ControlledByMonarch
        | ObjectPredicate::CountsAsNamed(_) => return Err(EngineFault::AbilityDefinition),
    })
}

/// Whether an Aura token definition shares a value of `shared` with any card
/// exiled with `bearer` (rules 607.2a and 702.16c).
fn token_shares_with_exiled(
    query: RulesQuery<'_>,
    token: &TokenDefinition,
    shared: SharedQuality,
    bearer: &ObjectReference,
) -> Result<bool, EngineFault> {
    let exiled = query
        .exiled_shared_values(shared, bearer)
        .ok_or(EngineFault::Characteristics)?;
    let matched = match shared {
        SharedQuality::Of(vizier_rules::ObjectQuality::CardType) => {
            exiled.iter().any(|value| match value {
                QualityValue::CardType(id) => token.type_line.card_types.contains(id),
                QualityValue::Name(_)
                | QualityValue::CreatureType(_)
                | QualityValue::Color(_)
                | QualityValue::CounterKind(_)
                | QualityValue::CardTypeSet(_)
                | QualityValue::ColorSet(_) => false,
            })
        }
        SharedQuality::Of(vizier_rules::ObjectQuality::CreatureType) => {
            exiled.iter().any(|value| match value {
                QualityValue::CreatureType(id) => token.type_line.subtypes.contains(id),
                QualityValue::Name(_)
                | QualityValue::CardType(_)
                | QualityValue::Color(_)
                | QualityValue::CounterKind(_)
                | QualityValue::CardTypeSet(_)
                | QualityValue::ColorSet(_) => false,
            })
        }
        SharedQuality::Of(vizier_rules::ObjectQuality::Color) => {
            exiled.iter().any(|value| match value {
                QualityValue::Color(bit) => token.colors.bits() & bit != 0,
                QualityValue::Name(_)
                | QualityValue::CardType(_)
                | QualityValue::CreatureType(_)
                | QualityValue::CounterKind(_)
                | QualityValue::CardTypeSet(_)
                | QualityValue::ColorSet(_) => false,
            })
        }
        SharedQuality::Of(vizier_rules::ObjectQuality::Name) => {
            exiled.iter().any(|value| match value {
                QualityValue::Name(id) => token.name == *id,
                QualityValue::CardType(_)
                | QualityValue::CreatureType(_)
                | QualityValue::Color(_)
                | QualityValue::CounterKind(_)
                | QualityValue::CardTypeSet(_)
                | QualityValue::ColorSet(_) => false,
            })
        }
        // No protection names a whole set of card types.
        SharedQuality::Of(
            vizier_rules::ObjectQuality::CounterKind
            | vizier_rules::ObjectQuality::CardTypeSet
            | vizier_rules::ObjectQuality::ColorSet,
        ) => false,
        SharedQuality::CardTypeAmong(mask) => exiled.iter().any(|value| match value {
            QualityValue::CardType(id) => RegionCardType::ALL
                .into_iter()
                .filter(|kind| kind.runtime_bit() & mask != 0)
                .filter_map(|kind| query.pack.region_card_type_id(kind))
                .any(|bit_id| bit_id == *id && token.type_line.card_types.contains(id)),
            QualityValue::Name(_)
            | QualityValue::CreatureType(_)
            | QualityValue::Color(_)
            | QualityValue::CounterKind(_)
            | QualityValue::CardTypeSet(_)
            | QualityValue::ColorSet(_) => false,
        }),
    };
    Ok(matched)
}

/// Use actual source characteristics, even when the source is an ability's
/// source object or no longer exists and must be read from last-known state.
fn reference_protection_types(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    source: &ObjectReference,
) -> Result<ProtectionSourceTypes, EngineFault> {
    let from_current = |current: &crate::state::CurrentCharacteristics| {
        let includes = |name| {
            pack.catalog()
                .registries
                .card_types
                .id_for(name)
                .is_some_and(|id| current.type_line.card_types.contains(&id))
        };
        ProtectionSourceTypes {
            artifact: includes("Artifact"),
            instant: includes("Instant"),
        }
    };
    match source {
        ObjectReference::LastKnown(id) => state
            .last_known
            .get(*id)
            .map(|known| from_current(&known.characteristics))
            .ok_or(EngineFault::Characteristics),
        ObjectReference::Live(id) => {
            let object = state
                .objects()
                .get(*id)
                .ok_or(EngineFault::Characteristics)?;
            if let Representation::Ability { source, .. } = &object.representation {
                return reference_protection_types(state, pack, rules, source);
            }
            // An emblem has no types and no colors (rule 114.3).
            if matches!(object.representation, Representation::Emblem { .. }) {
                return Ok(ProtectionSourceTypes::default());
            }
            derive_characteristics_shared(state, pack.catalog(), rules, *id)
                .map(|current| from_current(&current))
                .map_err(|_| EngineFault::Characteristics)
        }
    }
}

/// Artifact is a card type, independent of colors, including on an ability's
/// source and on last-known characteristics after that source leaves play.
pub(super) fn reference_is_artifact(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    source: &ObjectReference,
) -> Result<bool, EngineFault> {
    super::targeting_restriction::reference_has_permanent_types(
        state,
        pack,
        rules,
        source,
        &[vizier_content_magic::PermanentType::Artifact],
    )
}

pub(super) fn prevent_damage(
    query: RulesQuery<'_>,
    state: &MagicState,
    mut damage: DamageEvent,
) -> Result<Option<DamageEvent>, EngineFault> {
    // Each damaged player is read once for the batch.
    let mut players = BTreeMap::new();
    for assignment in &mut damage.assignments {
        let unpreventable = super::damage_prevention_prohibition::holds_for(
            &query,
            &assignment.source,
            assignment.combat,
        );
        let restricted = !assignment.combat
            && super::damage_interception_policy::forbids_creature_interception(
                &query,
                &assignment.source,
            );
        let mut recipients = Vec::with_capacity(assignment.recipients.len());
        for recipient in assignment.recipients.iter().copied() {
            let prevented = !unpreventable
                && match recipient {
                    DamageRecipient::Object { object, .. } => {
                        (!restricted
                            || !super::damage_interception_policy::is_creature(&query, object)?)
                            && protected_from_damage_source(
                                query,
                                state,
                                object,
                                &assignment.source,
                            )?
                            // "Damage that would be dealt to that creature
                            // can't be prevented" (rule 615.12).
                            && !super::rule_query_effect::restricts_object(
                                query,
                                super::rule_query_effect::CANT_PREVENT_OR_REDIRECT_DAMAGE_TO_OBJECT,
                                object,
                            )
                    }
                    DamageRecipient::Player { game, player, .. } => {
                        game == query.address().game && {
                            let protections = match players.entry(player) {
                                Entry::Occupied(known) => known.into_mut(),
                                Entry::Vacant(new) => new.insert(query.player_protections(player)?),
                            };
                            query.protects_from(protections, &assignment.source, None)?
                        }
                    }
                };
            if prevented {
                let (amount, by) = match recipient {
                    DamageRecipient::Object { object, amount } => {
                        (amount, Some(ObjectReference::Live(object)))
                    }
                    DamageRecipient::Player { amount, .. } => (amount, None),
                };
                if amount > crate::state::GameInt::ZERO {
                    damage
                        .prevention
                        .push(crate::state::DamagePrevention::Receipt(Box::new(
                            crate::state::PreventedDamageReceipt {
                                source: assignment.source.clone(),
                                recipient,
                                by,
                            },
                        )));
                }
            } else {
                recipients.push(recipient);
            }
        }
        assignment.recipients = recipients;
    }
    damage
        .assignments
        .retain(|assignment| !assignment.recipients.is_empty());
    Ok((!damage.assignments.is_empty() || !damage.prevention.is_empty()).then_some(damage))
}

pub(super) fn reference_colors(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    source: &ObjectReference,
) -> Result<ColorSet, EngineFault> {
    match source {
        ObjectReference::LastKnown(last_known) => state
            .last_known
            .get(*last_known)
            .map(|known| known.characteristics.colors)
            .ok_or(EngineFault::Characteristics),
        ObjectReference::Live(object) => {
            let object_state = state
                .objects()
                .get(*object)
                .ok_or(EngineFault::Characteristics)?;
            if let Representation::Ability { source, .. } = &object_state.representation {
                return reference_colors(state, pack, rules, source);
            }
            if matches!(object_state.representation, Representation::Emblem { .. }) {
                return Ok(ColorSet::default());
            }
            derive_characteristics_shared(state, pack.catalog(), rules, *object)
                .map(|current| current.colors)
                .map_err(|_| EngineFault::Characteristics)
        }
    }
}
