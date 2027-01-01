#[path = "catalog_target_teamwork_validation.rs"]
mod teamwork;
#[path = "catalog_target_zone_characteristics.rs"]
mod zone_characteristics;
use super::validation::{
    require_ids, valid_mana_value_expression, validate_canonical_colors, validate_canonical_ids,
    validate_distinct_colors,
};
use super::{AbilityZone, ArtifactError, TargetPredicate};

pub(super) fn validate_target_predicate(
    predicate: &TargetPredicate,
    card_type_count: usize,
    keyword_count: usize,
    subtype_count: usize,
    supertype_count: usize,
) -> Result<(), ArtifactError> {
    validate_target_predicate_order(
        predicate,
        card_type_count,
        keyword_count,
        subtype_count,
        supertype_count,
        true,
    )
}

pub(super) fn validate_target_predicate_preserving_subtype_order(
    predicate: &TargetPredicate,
    card_type_count: usize,
    keyword_count: usize,
    subtype_count: usize,
    supertype_count: usize,
) -> Result<(), ArtifactError> {
    validate_target_predicate_order(
        predicate,
        card_type_count,
        keyword_count,
        subtype_count,
        supertype_count,
        false,
    )
}

/// Each count of a target predicate names a program that only reads the game
/// (rules 601.2c and 608.2b).
pub(super) fn validate_target_counts(
    catalog: &super::DefinitionCatalog,
    targets: &[super::TargetGroupDefinition],
) -> Result<(), ArtifactError> {
    for target in targets {
        let mut predicate = &target.predicate;
        // The inputs that the wrappers of the group read.
        let mut group_inputs = Vec::new();
        loop {
            match predicate {
                TargetPredicate::UpToCount { count, inner } => {
                    group_inputs.push(count);
                    predicate = inner;
                }
                TargetPredicate::Related { relation, inner } => {
                    group_inputs.extend(relation.input());
                    predicate = inner;
                }
                TargetPredicate::SameController(inner) | TargetPredicate::SameOwner(inner) => {
                    predicate = inner;
                }
                _ => break,
            }
        }
        if let TargetPredicate::PlayerHolding { program } = predicate
            && !catalog.program(*program).is_some_and(tests_a_player)
        {
            return Err(ArtifactError::InvalidReference);
        }
        let inputs: &[crate::TargetPredicateInput] =
            if let TargetPredicate::ObjectMatching { inputs, .. } = predicate {
                inputs
            } else if let TargetPredicate::StackObject(crate::StackObjectTarget {
                matching: Some(matching),
                ..
            }) = predicate
            {
                &matching.inputs
            } else {
                &[]
            };
        if group_inputs.contains(&&crate::TargetPredicateInput::ControllerGraveyardSize) {
            return Err(ArtifactError::InvalidReference);
        }
        for input in group_inputs.into_iter().chain(inputs) {
            if let crate::TargetPredicateInput::Counted { program, .. } = input
                && !catalog
                    .program(*program)
                    .is_some_and(crate::guards_declared_rule)
            {
                return Err(ArtifactError::InvalidReference);
            }
        }
    }
    Ok(())
}

/// A test of a target player reads the source, the controller and the
/// player, and it changes nothing.
fn tests_a_player(program: &vizier_rules::Program) -> bool {
    use vizier_rules::{ProgramKind, ValueType};
    // The source, its controller, the player in question and, where the test
    // reads it, the player of the event.
    let types = || {
        program
            .parameters
            .iter()
            .map(|parameter| parameter.value_type)
    };
    let parameters = types().eq([ValueType::Object, ValueType::Player, ValueType::Player])
        || types().eq([
            ValueType::Object,
            ValueType::Player,
            ValueType::Player,
            ValueType::Player,
        ]);
    program.kind == ProgramKind::TriggerCondition && program.captures.is_empty() && parameters
}

/// Two to four kinds, each of another domain. A kind with no condition
/// accepts every object of its domain.
fn validate_kinds(
    kinds: &[(crate::TargetObjectDomain, vizier_rules::ObjectPredicate)],
    inputs: &[crate::TargetPredicateInput],
    subtype_count: usize,
) -> Result<(), ArtifactError> {
    use crate::TargetObjectDomain as Domain;
    use vizier_rules::ObjectPredicate;
    let domains = kinds.iter().enumerate().all(|(index, (domain, _))| {
        matches!(
            domain,
            Domain::Permanent
                | Domain::Spell
                | Domain::Graveyard
                | Domain::ControllerGraveyard
                | Domain::Exile
        ) && kinds[..index].iter().all(|(earlier, _)| earlier != domain)
    });
    let both_graveyards = kinds.iter().any(|(domain, _)| *domain == Domain::Graveyard)
        && kinds
            .iter()
            .any(|(domain, _)| *domain == Domain::ControllerGraveyard);
    if !(2..=4).contains(&kinds.len()) || !domains || both_graveyards {
        return Err(ArtifactError::InvalidReference);
    }
    let every = ObjectPredicate::All(Vec::new());
    let members = kinds
        .iter()
        .filter(|(_, predicate)| *predicate != every)
        .map(|(_, predicate)| predicate.clone())
        .collect::<Vec<_>>();
    if members.is_empty() {
        return if inputs.is_empty() {
            Ok(())
        } else {
            Err(ArtifactError::InvalidReference)
        };
    }
    validate_matching_predicate(&ObjectPredicate::All(members), inputs, subtype_count)
}

pub(crate) fn validate_matching_predicate(
    predicate: &vizier_rules::ObjectPredicate,
    inputs: &[crate::TargetPredicateInput],
    subtype_count: usize,
) -> Result<(), ArtifactError> {
    validate_candidate(predicate, inputs, subtype_count, None)
}

fn validate_candidate(
    predicate: &vizier_rules::ObjectPredicate,
    inputs: &[crate::TargetPredicateInput],
    subtype_count: usize,
    domain: Option<crate::TargetObjectDomain>,
) -> Result<(), ArtifactError> {
    use vizier_rules::ObjectPredicate;
    let types = inputs
        .iter()
        .map(|input| match input {
            crate::TargetPredicateInput::Source
            | crate::TargetPredicateInput::SourceSuccessor
            | crate::TargetPredicateInput::EventSuccessor => Ok(vizier_rules::ValueType::Object),
            crate::TargetPredicateInput::Controller
            | crate::TargetPredicateInput::EventPlayer
            | crate::TargetPredicateInput::DefendingPlayer
            | crate::TargetPredicateInput::ActivePlayer => Ok(vizier_rules::ValueType::Player),
            crate::TargetPredicateInput::ControllerGraveyardSize => {
                use crate::TargetObjectDomain::{Permanent, Spell};
                if !matches!(domain, Some(Spell | Permanent)) {
                    return Err(ArtifactError::InvalidReference);
                }
                Ok(vizier_rules::ValueType::Int)
            }
            crate::TargetPredicateInput::SourceTimesKicked
            | crate::TargetPredicateInput::ScaledX { .. }
            | crate::TargetPredicateInput::EventAmount => Ok(vizier_rules::ValueType::Int),
            crate::TargetPredicateInput::EventObject(number) => match number {
                vizier_rules::ObjectNumber::CastPositionThisTurn
                | vizier_rules::ObjectNumber::ControllerGraveyardCardCount => {
                    Err(ArtifactError::InvalidReference)
                }
                vizier_rules::ObjectNumber::Power
                | vizier_rules::ObjectNumber::Toughness
                | vizier_rules::ObjectNumber::ManaValue
                | vizier_rules::ObjectNumber::ColorCount
                | vizier_rules::ObjectNumber::PowerPlusToughness
                | vizier_rules::ObjectNumber::BasePower
                | vizier_rules::ObjectNumber::BaseToughness
                | vizier_rules::ObjectNumber::CommandZoneCasts
                | vizier_rules::ObjectNumber::ToxicValue => Ok(vizier_rules::ValueType::Int),
            },
            crate::TargetPredicateInput::Subtype(subtype) => {
                require_ids(std::slice::from_ref(subtype), subtype_count)
                    .map(|()| vizier_rules::ValueType::Subtype)
            }
            // The program of a count is checked with its ability.
            crate::TargetPredicateInput::ChosenX | crate::TargetPredicateInput::Counted { .. } => {
                Ok(vizier_rules::ValueType::Int)
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    vizier_rules::verify_predicate_inputs(predicate, &types)
        .map_err(|_| ArtifactError::InvalidReference)?;
    for (index, input) in inputs.iter().enumerate() {
        if *input == crate::TargetPredicateInput::ControllerGraveyardSize
            && !candidate_comparison(predicate, index)
        {
            return Err(ArtifactError::InvalidReference);
        }
    }
    let mut known = true;
    predicate.visit(&mut |node| {
        known &= match node {
            ObjectPredicate::Supertype(tag) => crate::Supertype::from_runtime_tag(*tag).is_some(),
            ObjectPredicate::Keyword(tag) => {
                crate::GrantedKeyword::from_runtime_tag(*tag).is_some()
            }
            // A target predicate has no register of a chosen color.
            ObjectPredicate::HasColorInput(_)
            | ObjectPredicate::HasCardNameInput(_)
            | ObjectPredicate::HasCardTypeInput(_) => false,
            ObjectPredicate::Colors(mask) => mask & !0b1_1111 == 0,
            // This validator also admits target and payment selections. The
            // controller counts are only admitted in their dedicated readers.
            ObjectPredicate::Compare { number, .. }
            | ObjectPredicate::CompareInput { number, .. }
            | ObjectPredicate::ParityInput { number, .. } => match number {
                vizier_rules::ObjectNumber::ControllerGraveyardCardCount => false,
                // Only a live spell target reads the turn's cast sequence.
                // Verification requires equality with a positive literal.
                vizier_rules::ObjectNumber::CastPositionThisTurn => {
                    domain == Some(crate::TargetObjectDomain::Spell)
                }
                vizier_rules::ObjectNumber::Power
                | vizier_rules::ObjectNumber::Toughness
                | vizier_rules::ObjectNumber::ManaValue
                | vizier_rules::ObjectNumber::ColorCount
                | vizier_rules::ObjectNumber::PowerPlusToughness
                | vizier_rules::ObjectNumber::BasePower
                | vizier_rules::ObjectNumber::BaseToughness
                | vizier_rules::ObjectNumber::CommandZoneCasts
                | vizier_rules::ObjectNumber::ToxicValue => true,
            },
            ObjectPredicate::All(_)
            | ObjectPredicate::Any(_)
            | ObjectPredicate::Not(_)
            | ObjectPredicate::CardTypes(_)
            | ObjectPredicate::Subtype(_)
            | ObjectPredicate::Colorless
            | ObjectPredicate::ControlledBy(_)
            | ObjectPredicate::ControlledByOpponentOf(_) | ObjectPredicate::ControlledByMonarch
            | ObjectPredicate::SameObject(_)
            | ObjectPredicate::OwnedBy(_) | ObjectPredicate::OwnedByOpponentOf(_)
            | ObjectPredicate::Token
            | ObjectPredicate::Tapped
            | ObjectPredicate::Attacking
            | ObjectPredicate::Modified
            | ObjectPredicate::HasCounter
            | ObjectPredicate::CounterCount { .. }
            | ObjectPredicate::State(_)
            | ObjectPredicate::ChosenBySource { .. }
            | ObjectPredicate::AttachedTo(_)
            // The verifier admits only the form that compares with one
            // object: a target predicate has no set input.
            | ObjectPredicate::KeywordFamily(_)
            | ObjectPredicate::AttackingPlayer { .. }
            | ObjectPredicate::InSet { .. }
            | ObjectPredicate::AttachedToPlayer { .. }
            | ObjectPredicate::HasAttached(_)
            | ObjectPredicate::InBlockWith { .. }
            | ObjectPredicate::ActedWith { .. }
            | ObjectPredicate::CountersPut { .. }
            | ObjectPredicate::SharesWithExiled { .. }
            | ObjectPredicate::SharesWithPresent { .. }
            | ObjectPredicate::ExtremeAmongPresent { .. }
            | ObjectPredicate::PairedWith(_)
            | ObjectPredicate::ManaSpentFrom { .. }
            // The engine reads the targets and the cast record of a spell.
            | ObjectPredicate::TargetsPermanent(_)
            | ObjectPredicate::TargetsPlayer(_)
            | ObjectPredicate::OnStack(_)
            | ObjectPredicate::AbilityOf(_)
            | ObjectPredicate::CastFrom { .. }
            | ObjectPredicate::DamagedThisTurnBy(_) | ObjectPredicate::ConvokedSource(_)
            | ObjectPredicate::DamagedPlayerThisTurn(_)
            | ObjectPredicate::NonManaActivatedAbility
            | ObjectPredicate::HasBasicLandType
            | ObjectPredicate::BlockRelation { .. }
            | ObjectPredicate::Shares { .. }
            // The evaluator resolves a card name for one object as it does
            // for a selection.
            | ObjectPredicate::CardName(_) | ObjectPredicate::CountsAsNamed(_)
            | ObjectPredicate::CardProperty(_)
            | ObjectPredicate::Blocking => true,
        };
    });
    if known && !negates_chosen_x(predicate, inputs, false) {
        Ok(())
    } else {
        Err(ArtifactError::InvalidReference)
    }
}

/// The count belongs to the outer target. No relation may use the same
/// input in a predicate about a different object.
fn candidate_comparison(predicate: &vizier_rules::ObjectPredicate, index: usize) -> bool {
    use vizier_rules::ObjectPredicate;
    fn check(
        node: &ObjectPredicate,
        index: usize,
        outer: bool,
        found: &mut bool,
    ) -> bool {
        if node.inputs().any(|(slot, _)| usize::from(slot) == index) {
            if !outer || !matches!(node, ObjectPredicate::CompareInput { .. }) {
                return false;
            }
            *found = true;
        }
        let same = outer
            && matches!(
                node,
                ObjectPredicate::All(_) | ObjectPredicate::Any(_) | ObjectPredicate::Not(_)
            );
        node.children()
            .iter()
            .all(|child| check(child, index, same, found))
    }

    let mut found = false;
    check(predicate, index, true, &mut found) && found
}

/// Before X is chosen the engine accepts every candidate of a comparison with
/// it, so no negation can enclose one.
fn negates_chosen_x(
    predicate: &vizier_rules::ObjectPredicate,
    inputs: &[crate::TargetPredicateInput],
    negated: bool,
) -> bool {
    use vizier_rules::ObjectPredicate;
    if let ObjectPredicate::CompareInput { input, .. } = predicate {
        return negated
            && inputs.get(usize::from(*input)) == Some(&crate::TargetPredicateInput::ChosenX);
    }
    let negated = negated != matches!(predicate, ObjectPredicate::Not(_));
    predicate
        .children()
        .iter()
        .any(|child| negates_chosen_x(child, inputs, negated))
}

fn validate_target_predicate_order(
    predicate: &TargetPredicate,
    card_type_count: usize,
    keyword_count: usize,
    subtype_count: usize,
    supertype_count: usize,
    require_subtype_order: bool,
) -> Result<(), ArtifactError> {
    // What a group states about its targets together names nothing.
    let predicate = predicate.individual();
    let (card_types, require_nonempty) = if let Some(types) =
        zone_characteristics::card_types(predicate, subtype_count)
    {
        (types?, false)
    } else {
        match predicate {
            TargetPredicate::OpponentPermanentTypes(card_types)
            | TargetPredicate::PermanentTypes(card_types)
            | TargetPredicate::PermanentEnteredThisTurn { card_types, .. }
            | TargetPredicate::PermanentTypesOtherThanTarget { card_types, .. }
            | TargetPredicate::PermanentTypesOtherThanAttachedObject(card_types)
            | TargetPredicate::ActivatedAbilityFromSourceTypes(card_types)
            | TargetPredicate::PermanentTypeColors { card_types, .. }
            | TargetPredicate::PermanentTypesOrSubtypes { card_types, .. }
            | TargetPredicate::PermanentTypesMatchingTarget {
                matching_types: card_types,
                ..
            }
            | TargetPredicate::GiftConditionalSpellTypes(card_types)
            | TargetPredicate::SpellTypes(card_types)
            | TargetPredicate::SpellCardTypesTargetingSourceControllerPermanent {
                card_types,
                ..
            } => (Some(card_types), true),
            TargetPredicate::SpellTargetingSourceControllerPermanent {
                card_types,
                subtypes,
                ..
            } => {
                if card_types.is_empty() && subtypes.is_empty() {
                    return Err(ArtifactError::InvalidReference);
                }
                validate_spell_targeting_subtypes(subtypes, subtype_count, require_subtype_order)?;
                (Some(card_types), false)
            }
            TargetPredicate::ZoneCards {
                zone,
                card_types,
                required_supertypes,
                required_subtypes,
            } => {
                if !matches!(
                    zone,
                    AbilityZone::Graveyard | AbilityZone::Library | AbilityZone::Hand
                ) || required_supertypes
                    .windows(2)
                    .any(|pair| pair[0].index() >= pair[1].index())
                    || required_subtypes
                        .windows(2)
                        .any(|pair| pair[0].index() >= pair[1].index())
                {
                    return Err(ArtifactError::InvalidReference);
                }
                require_ids(required_supertypes, supertype_count)?;
                require_ids(required_subtypes, subtype_count)?;
                (Some(card_types), false)
            }
            TargetPredicate::TargetPlayerZoneCards {
                zone, card_types, ..
            } => {
                if !matches!(zone, AbilityZone::Graveyard) {
                    return Err(ArtifactError::InvalidReference);
                }
                (Some(card_types), false)
            }
            TargetPredicate::TeamworkConditionalManaValue { types, .. } => (Some(types), true),
            TargetPredicate::ObjectNumericComparison(comparison) => {
                (Some(&comparison.required_types), false)
            }
            TargetPredicate::PermanentWithoutKeyword { required_types, .. } => {
                (Some(required_types), true)
            }
            TargetPredicate::PermanentAttachedToTypes {
                attached_to_types, ..
            }
            | TargetPredicate::PermanentAttachedToTypesByController {
                attached_to_types, ..
            } => (Some(attached_to_types), true),
            TargetPredicate::ObjectMatching {
                domain,
                predicate,
                inputs,
            } => {
                // "Target permanent or player" has no condition on the
                // permanent.
                if !matches!(
                    domain,
                    crate::TargetObjectDomain::AnyPermanentOrPlayer
                        | crate::TargetObjectDomain::AnyPermanentOrOpponent
                ) || !inputs.is_empty()
                    || *predicate != vizier_rules::ObjectPredicate::All(Vec::new())
                {
                    validate_candidate(predicate, inputs, subtype_count, Some(*domain))?;
                }
                (None, false)
            }
            TargetPredicate::KindsMatching { kinds, inputs } => {
                validate_kinds(kinds, inputs, subtype_count)?;
                (None, false)
            }
            TargetPredicate::StackObject(filter) => {
                if let Some(matching) = &filter.matching {
                    validate_matching_predicate(
                        &matching.predicate,
                        &matching.inputs,
                        subtype_count,
                    )?;
                }
                (None, false)
            }
            _ => (None, false),
        }
    };
    if let Some(card_types) = card_types {
        if (require_nonempty && card_types.is_empty())
            || card_types
                .windows(2)
                .any(|pair| pair[0].index() >= pair[1].index())
        {
            return Err(ArtifactError::InvalidReference);
        }
        require_ids(card_types, card_type_count)?;
    }
    if let TargetPredicate::SpellSubtypes(subtypes) = predicate {
        // Preserve the printed order of alternatives for the cast trigger renderer.
        validate_nonempty_ordered_ids(subtypes, subtype_count, false)?;
    }
    if let TargetPredicate::PermanentSubtypes(subtypes) = predicate {
        validate_nonempty_ordered_ids(subtypes, subtype_count, require_subtype_order)?;
    }
    if let TargetPredicate::PermanentTypesOrSubtypes { subtypes, .. } = predicate {
        validate_nonempty_ordered_ids(subtypes, subtype_count, true)?;
    }
    if let TargetPredicate::PermanentWithoutSubtypes(subtypes)
    | TargetPredicate::ActivePlayerContinuousCreatureWithoutSubtypes(subtypes) = predicate
    {
        validate_nonempty_ordered_ids(subtypes, subtype_count, true)?;
    }
    match predicate {
        TargetPredicate::PermanentAttachedToTypes {
            required_subtypes, ..
        }
        | TargetPredicate::PermanentAttachedToTypesByController {
            required_subtypes, ..
        } => validate_canonical_ids(required_subtypes, subtype_count, true)?,
        _ => {}
    }
    if let TargetPredicate::PermanentWithoutKeyword {
        required_types,
        keyword,
    } = predicate
    {
        validate_canonical_ids(required_types, card_type_count, true)?;
        validate_canonical_ids(std::slice::from_ref(keyword), keyword_count, true)?;
    }
    if let TargetPredicate::PermanentCharacteristics {
        required_types,
        required_supertypes,
        required_subtypes,
        required_keywords,
        required_colors,
        excluded_types,
        excluded_colors,
        excluded_supertypes,
        excluded_subtypes,
        excluded_keywords,
        controller,
        owner,
        nontoken,
        attacking,
        exclude_source,
        comparisons,
    } = predicate
    {
        validate_canonical_ids(required_types, card_type_count, false)?;
        validate_canonical_ids(required_supertypes, supertype_count, false)?;
        validate_canonical_ids(required_subtypes, subtype_count, false)?;
        validate_canonical_ids(required_keywords, keyword_count, false)?;
        if !required_colors.is_empty() {
            validate_canonical_colors(required_colors)?;
        }
        validate_canonical_ids(excluded_types, card_type_count, false)?;
        if !excluded_colors.is_empty() {
            validate_canonical_colors(excluded_colors)?;
        }
        validate_canonical_ids(excluded_supertypes, supertype_count, false)?;
        validate_canonical_ids(excluded_subtypes, subtype_count, false)?;
        validate_canonical_ids(excluded_keywords, keyword_count, false)?;
        if required_types.is_empty()
            && required_supertypes.is_empty()
            && required_subtypes.is_empty()
            && required_keywords.is_empty()
            && required_colors.is_empty()
            && excluded_types.is_empty()
            && excluded_colors.is_empty()
            && excluded_supertypes.is_empty()
            && excluded_subtypes.is_empty()
            && excluded_keywords.is_empty()
            && controller == &crate::TargetControllerRelation::Any
            && owner == &crate::TargetOwnerRelation::Any
            && !nontoken
            && attacking.is_none()
            && !exclude_source
            && comparisons.is_empty()
        {
            return Err(ArtifactError::InvalidReference);
        }
    }
    if let TargetPredicate::ObjectNumericComparison(comparison) = predicate
        && !valid_mana_value_expression(&comparison.operand)
    {
        return Err(ArtifactError::InvalidReference);
    }
    if let TargetPredicate::ObjectNumericComparison(comparison) = predicate
        && matches!(
            comparison.value,
            crate::TargetNumericValue::Counter(_) | crate::TargetNumericValue::Toughness
        )
        && comparison.role != crate::TargetObjectRole::Permanent
    {
        return Err(ArtifactError::InvalidReference);
    }
    teamwork::validate(predicate)?;
    if let TargetPredicate::PermanentColors(colors)
    | TargetPredicate::PermanentTypeColors { colors, .. }
    | TargetPredicate::SpellColors(colors)
    | TargetPredicate::SpellOrPermanentColors(colors)
    | TargetPredicate::SpellOrPermanentColorsConditional(colors)
    | TargetPredicate::SpellOrCreatureColors(colors) = predicate
        && validate_distinct_colors(colors).is_err()
    {
        return Err(ArtifactError::InvalidReference);
    }
    Ok(())
}

fn validate_spell_targeting_subtypes(
    subtypes: &[crate::SubtypeId],
    subtype_count: usize,
    require_subtype_order: bool,
) -> Result<(), ArtifactError> {
    if subtypes
        .windows(2)
        .any(|pair| require_subtype_order && pair[0].index() >= pair[1].index())
    {
        return Err(ArtifactError::InvalidReference);
    }
    require_ids(subtypes, subtype_count)
}

fn validate_nonempty_ordered_ids(
    ids: &[crate::SubtypeId],
    count: usize,
    require_order: bool,
) -> Result<(), ArtifactError> {
    if ids.is_empty()
        || (require_order
            && ids
                .windows(2)
                .any(|pair| pair[0].index() >= pair[1].index()))
    {
        return Err(ArtifactError::InvalidReference);
    }
    require_ids(ids, count)
}

#[cfg(test)]
mod entry_history_tests {
    use super::*;
    use crate::CardTypeId;

    #[test]
    fn entry_history_requires_nonempty_known_canonical_types() {
        let target = |card_types| TargetPredicate::PermanentEnteredThisTurn {
            card_types,
            tokens_only: true,
        };
        assert!(validate_target_predicate(&target(vec![]), 1, 0, 0, 0).is_err());
        assert!(
            validate_target_predicate(&target(vec![CardTypeId::from_index(1)]), 1, 0, 0, 0)
                .is_err()
        );
        assert!(
            validate_target_predicate(&target(vec![CardTypeId::from_index(0)]), 1, 0, 0, 0).is_ok()
        );
    }
}

#[cfg(test)]
mod controller_count_selection_tests {
    use super::*;
    use vizier_rules::{IntegerComparison, ObjectNumber, ObjectPredicate};

    #[test]
    fn target_graveyard_bound_needs_the_current_spell_or_permanent() {
        use crate::TargetObjectDomain::{Exile, Graveyard, Permanent, Spell};
        let comparison = ObjectPredicate::CompareInput {
            number: ObjectNumber::ManaValue,
            comparison: IntegerComparison::LessThanOrEqual,
            input: 0,
        };
        let inputs = vec![crate::TargetPredicateInput::ControllerGraveyardSize];
        assert!(validate_matching_predicate(&comparison, &inputs, 0).is_err());
        let valid = |domain, predicate| {
            let target = TargetPredicate::ObjectMatching {
                domain,
                predicate,
                inputs: inputs.clone(),
            };
            validate_target_predicate(&target, 0, 0, 0, 0).is_ok()
        };
        assert!(valid(Spell, comparison.clone()));
        assert!(valid(Permanent, comparison.clone()));
        assert!(!valid(Graveyard, comparison.clone()));
        assert!(!valid(Exile, comparison.clone()));
        assert!(!valid(Permanent, ObjectPredicate::AttachedTo(Box::new(comparison))));
    }

    #[test]
    fn cast_order_requires_a_live_spell_target_and_a_positive_literal() {
        use crate::TargetObjectDomain;
        let place = |value| ObjectPredicate::Compare {
            number: ObjectNumber::CastPositionThisTurn,
            comparison: IntegerComparison::Equal,
            value,
        };
        let valid = |domain, predicate| {
            let target = TargetPredicate::ObjectMatching {
                domain,
                predicate,
                inputs: vec![],
            };
            validate_target_predicate(&target, 0, 0, 0, 0).is_ok()
        };
        assert!(valid(TargetObjectDomain::Spell, place(2)));
        assert!(!valid(TargetObjectDomain::Spell, place(0)));
        assert!(!valid(TargetObjectDomain::Permanent, place(2)));
        assert!(validate_matching_predicate(&place(2), &[], 0).is_err());
    }

    #[test]
    fn target_and_payment_selection_do_not_admit_controller_counts() {
        {
            let number = ObjectNumber::ControllerGraveyardCardCount;
            let count = ObjectPredicate::Compare {
                number,
                comparison: IntegerComparison::Equal,
                value: 3,
            };
            assert!(validate_matching_predicate(&count, &[], 0).is_err());
            let input = ObjectPredicate::CompareInput {
                number: ObjectNumber::ManaValue,
                comparison: IntegerComparison::Equal,
                input: 0,
            };
            assert!(
                validate_matching_predicate(
                    &input,
                    &[crate::TargetPredicateInput::EventObject(number)],
                    0,
                )
                .is_err()
            );
        }
        let mana_value = ObjectPredicate::Compare {
            number: ObjectNumber::ManaValue,
            comparison: IntegerComparison::Equal,
            value: 3,
        };
        assert!(validate_matching_predicate(&mana_value, &[], 0).is_ok());
    }
}
