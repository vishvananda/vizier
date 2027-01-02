use crate::{
    AbilityDefinition, AbilitySource, AbilityTrait, AbilityZone, ActivationTiming,
    ActivationTracking, DefinitionCatalog, NumberExpr, TargetGroupDefinition, TargetPredicate,
};

use super::TermCase;
use super::token::{NumberStyle, NumberToken, PlayerReference, RulesTextErrorKind, RulesTextToken};

#[path = "activation_cost_order.rs"]
mod activation_cost_order;
#[path = "fragments_additional_cost.rs"]
mod additional_cost;
#[path = "fragments_casting_target.rs"]
mod casting_target;
#[path = "fragments_colors.rs"]
mod colors;
#[path = "fragments_creature_target.rs"]
mod creature_target;
#[path = "fragments_target.rs"]
mod target;
pub(super) use colors::append_canonical_oracle_colors;
pub(super) use colors::append_colors;
use target::append_numeric_target;
pub(super) use target::{append_alternative_subtypes, append_fixed_numeric_target};

pub(super) type TokenBuilder = vizier_content_text::TokenBuilder<RulesTextToken>;

impl vizier_content_text::TextToken for RulesTextToken {
    fn from_text(value: String) -> Self {
        Self::Text(value)
    }
    fn text_mut(&mut self) -> Option<&mut String> {
        if let Self::Text(value) = self {
            Some(value)
        } else {
            None
        }
    }
    fn into_text(self) -> Result<String, Self> {
        if let Self::Text(value) = self {
            Ok(value)
        } else {
            Err(self)
        }
    }
}

pub(super) fn target_phrase(
    catalog: &DefinitionCatalog,
    target: &TargetGroupDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    append_target_phrase(catalog, target, &mut output)?;
    validate_terms(catalog, output.as_slice())?;
    Ok(output.finish())
}

fn append_target_phrase(
    catalog: &DefinitionCatalog,
    target: &TargetGroupDefinition,
    output: &mut TokenBuilder,
) -> Result<(), RulesTextErrorKind> {
    match &target.predicate {
        TargetPredicate::SameController(_)
        | TargetPredicate::SameOwner(_)
        | TargetPredicate::Related { .. }
        | TargetPredicate::UpToCount { .. } => {
            return Err(RulesTextErrorKind::InvalidProgramShape("target group constraint"));
        }
        // A node-lowered ability prints its display template instead.
        TargetPredicate::ObjectMatching { .. }
        | TargetPredicate::PlayerHolding { .. }
        | TargetPredicate::KindsMatching { .. } => {
            return Err(RulesTextErrorKind::InvalidProgramShape("object predicate target"));
        }
        TargetPredicate::Any => output.text("any target"),
        TargetPredicate::Player => output.text("player"),
        TargetPredicate::CreatureOrPlaneswalker => output.text("creature or planeswalker"),
        TargetPredicate::PlayerOrPlaneswalker => output.text("player or planeswalker"),
        TargetPredicate::PlayerAttackedThisTurn => output.text("player who attacked this turn"),
        TargetPredicate::OpponentPlayer => output.text("opponent"),
        TargetPredicate::OpponentPlayerOrPlaneswalker => output.text("opponent or planeswalker"),
        TargetPredicate::Spell => output.text("spell"),
        TargetPredicate::StackObject(_) => output.text("spell or ability"),
        TargetPredicate::AttackingOrBlockingCreature => append_attacking_or_blocking(output),
        TargetPredicate::SpellWithSingleTarget => output.text("spell with a single target"),
        TargetPredicate::SpellNoncreature => output.text("noncreature spell"),
        TargetPredicate::SpellWithSingleTargetAtChosenXHalfManaValue => {
            output.text("spell with a single target");
        }
        TargetPredicate::Permanent => output.text("permanent"),
        TargetPredicate::PermanentOtherThanTarget { .. } => output.text("another permanent"),
        TargetPredicate::NonCommanderCreature => output.text("noncommander creature"),
        TargetPredicate::Historic => output.text("historic permanent"),
        TargetPredicate::PermanentNotEnchanted => output.text("permanent that isn't enchanted"),
        TargetPredicate::CreatureWithAttachedAura => {
            output.text("creature with another Aura attached to it");
        }
        TargetPredicate::FaceDownCreature => output.text("face-down creature"),
        TargetPredicate::PermanentTypesOtherThanAttachedObject(types) => {
            append_card_type_list(output, types, "or");
            output.text(" other than enchanted creature");
        }
        TargetPredicate::PermanentEnteredThisTurn { card_types, tokens_only } => {
            append_card_type_list(output, card_types, "or");
            if *tokens_only { output.text(" token"); }
            output.text(" that entered the battlefield this turn");
        }
        TargetPredicate::PermanentTypes(types)
        | TargetPredicate::PermanentTypesOtherThanTarget { card_types: types, .. } => {
            append_card_type_list(output, types, "or");
        }
        TargetPredicate::PermanentTypesMatchingTarget { .. }
        | TargetPredicate::CreatureWithoutSharedTypesWithTarget { .. }
        | TargetPredicate::DefendingPlayerCreature => {
            creature_target::append(output, &target.predicate);
        }
        TargetPredicate::SnowLand => output.text("snow land"),
        TargetPredicate::OpponentPermanentTypes(types) => {
            append_permanent_types_phrase(catalog, output, types);
            output.text(" an opponent controls");
        }
        TargetPredicate::GiftConditionalSpellTypes(types) | TargetPredicate::SpellTypes(types) => {
            append_card_type_list(output, types, "or");
            output.text(" spell");
        }
        TargetPredicate::SpellSubtypes(subtypes) => target::append_spell_subtypes(output, subtypes),
        TargetPredicate::SpellCharacteristics { required_types, .. } => {
            append_card_type_list(output, required_types, "or");
            output.text(" spell");
        }
        TargetPredicate::SpellTargetingSourceControllerPermanent {
            card_types,
            subtypes,
        } => append_spell_targeting_source_controller_permanent(output, card_types, subtypes),
        TargetPredicate::SpellCardTypesTargetingSourceControllerPermanent { .. } => {
            target::append_spell_card_types_target(output, &target.predicate);
        }
        TargetPredicate::BlockingCreature | TargetPredicate::BlockingCreatureControlledBy(_) => {
            output.text("blocking creature");
        }
        TargetPredicate::CreatureBlockingOrBlockedBySource => {
            target::append_creature_blocking_or_blocked_by_source(output);
        }
        TargetPredicate::BlockedAttackingCreature => output.text("blocked attacking creature"),
        TargetPredicate::CreatureBlockedBySource => output.text("creature it's blocking"),
        TargetPredicate::CreatureDealtDamageThisTurn => {
            output.text("creature that has been dealt damage this turn");
        }
        TargetPredicate::AttackingSourceControllerCreature { excluded_keywords } => {
            append_attacking_source_controller_creature(output, excluded_keywords);
        }
        TargetPredicate::DefendingPlayerPermanentTypes(types) => {
            append_card_type_list(output, types, "or");
            output.text(" defending player controls");
        }
        TargetPredicate::TappedCreature => output.text("tapped creature"),
        TargetPredicate::TappedCreatureControlledBy(controller) => {
            append_tapped_creature(output, *controller);
        }
        TargetPredicate::UntappedCreatureControlledBy(controller) => {
            append_untapped_creature(output, *controller);
        }
        TargetPredicate::CreaturePowerAtMost(maximum) => {
            append_creature_power_at_most(output, *maximum);
        }
        TargetPredicate::CreaturePowerToughness { power, toughness } => {
            append_creature_power_toughness(output, *power, *toughness);
        }
        TargetPredicate::CreatureToughnessAtMost {
            maximum,
            controller,
        } => append_creature_toughness_at_most(output, *maximum, *controller),
        TargetPredicate::PermanentColors(colors) => {
            append_colors(output, colors);
            output.text(" permanent");
        }
        TargetPredicate::PermanentTypeColors { card_types, colors } => {
            append_permanent_type_colors(output, card_types, colors);
        }
        TargetPredicate::ActivatedOrTriggeredAbility => {
            output.text("activated or triggered ability");
        }
        TargetPredicate::ActivatedAbilityFromSourceTypes(types) => {
            output.text("activated ability from an ");
            append_card_type_list(output, types, "or");
            output.text(" source");
        }
        TargetPredicate::PermanentSubtypes(subtypes) => {
            target::append_permanent_subtypes(output, catalog, subtypes);
        }
        TargetPredicate::PermanentTypesOrSubtypes {
            card_types,
            subtypes,
        } => {
            append_permanent_union(output, card_types, subtypes);
        }
        TargetPredicate::PermanentWithoutSubtypes(subtypes) => {
            target::append_permanent_without_subtypes(output, subtypes);
        }
        TargetPredicate::ActivePlayerContinuousCreatureWithoutSubtypes(subtypes) => {
            target::append_continuously_controlled_creature(output, subtypes);
        }
        TargetPredicate::WhiteEnchantmentWithoutCumulativeUpkeep => {
            output.text("white enchantment you control that doesn't have cumulative upkeep");
        }
        predicate @ TargetPredicate::PermanentCharacteristics { .. } => {
            append_permanent_characteristics(catalog, output, predicate, false);
        }
        TargetPredicate::PermanentWithoutKeyword {
            required_types,
            keyword,
        } => {
            append_card_type_list(output, required_types, "or");
            output.text(" without ");
            output.token(RulesTextToken::Keyword(*keyword, TermCase::Lowercase));
        }
        TargetPredicate::SourceControllerPermanentTypes(types) => {
            append_card_types(output, types, " or ");
            output.text(" you control");
        }
        TargetPredicate::PermanentAttachedToTypes { .. }
        | TargetPredicate::PermanentAttachedToTypesByController { .. } => {
            append_permanent_attached_to(output, &target.predicate);
        }
        TargetPredicate::TeamworkConditionalManaValue { types, maximum } => {
            let mut ordinary = target.clone();
            ordinary.predicate = TargetPredicate::PermanentTypes(types.clone());
            output.extend(target_phrase(catalog, &ordinary)?);
            output.text(" with mana value ");
            output.token(number(*maximum, NumberStyle::Digits));
            output.text(" or less");
        }
        TargetPredicate::ObjectNumericComparison(comparison) => {
            append_numeric_target(output, comparison);
        }
        TargetPredicate::SpellTargetingSource => output.text("spell that targets this creature"),
        // A conditional color restricts the effect, not the target choice.
        TargetPredicate::SpellOrPermanent
        | TargetPredicate::SpellOrPermanentColorsConditional(_) => {
            output.text("spell or permanent");
        }
        TargetPredicate::SpellColors(_)
        | TargetPredicate::SpellOrPermanentColors(_)
        | TargetPredicate::SpellOrCreatureColors(_)
        | TargetPredicate::SourceControllerGraveyardCreatureWithMutate => {
            casting_target::append(output, &target.predicate);
        }
        TargetPredicate::SourceControllerZoneCards { .. }
        | TargetPredicate::SourceControllerZoneCardsWithColors { .. }
        | TargetPredicate::SourceControllerZoneCreatureCardsWithAnySubtype { .. }
        | TargetPredicate::SourceControllerZoneCardsWithAnySubtype { .. }
        | TargetPredicate::SourceControllerZoneCardsWithTypesAndManaValue { .. }
        | TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue { .. }
        | TargetPredicate::ZoneCards { .. } => {
            output.extend(target_zone_card_phrase(catalog, target, "in")?);
        }
        TargetPredicate::TargetPlayerZoneCards {
            zone, card_types, ..
        } => append_target_player_zone_cards(output, *zone, card_types),
        TargetPredicate::CapturedCombatDamageGraveyardSpell => output.text("instant or sorcery card with mana value equal to the damage dealt from their graveyard"),
        TargetPredicate::CapturedDamageRecipientCreature => {
            output.text("creature that player controls");
        }
        TargetPredicate::SourceControllerLibraryCardWithSourceManaValue => {
            output.text("card in your library with the same mana value as this card");
        }
        TargetPredicate::SourceControllerLibraryCreatureCardWithSourceManaValue => {
            output.text("creature card in your library with the same mana value as this permanent");
        }
        TargetPredicate::AnteCard => output.text("card in the ante"),
    }
    Ok(())
}

pub(super) fn append_permanent_types_phrase(
    catalog: &DefinitionCatalog,
    output: &mut TokenBuilder,
    types: &[crate::CardTypeId],
) {
    let all_magic_permanent_types = types.len() == crate::MAGIC_PERMANENT_CARD_TYPES.len()
        && crate::MAGIC_PERMANENT_CARD_TYPES.iter().all(|name| {
            catalog
                .registries
                .card_types
                .id_for(name)
                .is_some_and(|id| types.contains(&id))
        });
    let all_permanent_types = types.len() == crate::PermanentType::ALL.len()
        && crate::PermanentType::ALL.iter().all(|permanent_type| {
            catalog
                .registries
                .card_types
                .id_for(permanent_type.oracle_name())
                .is_some_and(|id| types.contains(&id))
        });
    if all_magic_permanent_types || all_permanent_types {
        output.text("permanent");
    } else {
        append_card_type_list(output, types, "or");
    }
}

fn append_target_player_zone_cards(
    output: &mut TokenBuilder,
    zone: AbilityZone,
    card_types: &[crate::CardTypeId],
) {
    append_card_type_list(output, card_types, "or");
    output.text(if card_types.is_empty() {
        "card"
    } else {
        " card"
    });
    output.text(" from target player's ");
    output.token(RulesTextToken::Zone(zone));
}

fn append_creature_power_at_most(output: &mut TokenBuilder, maximum: i64) {
    output.text("creature with power ");
    output.token(number(maximum, NumberStyle::Digits));
    output.text(" or less");
}

fn append_creature_power_toughness(output: &mut TokenBuilder, power: i64, toughness: i64) {
    output.token(number(power, NumberStyle::Digits));
    output.text("/");
    output.token(number(toughness, NumberStyle::Digits));
    output.text(" creature");
}

fn append_spell_targeting_source_controller_permanent(
    output: &mut TokenBuilder,
    card_types: &[crate::CardTypeId],
    subtypes: &[crate::SubtypeId],
) {
    append_card_type_list(output, card_types, "or");
    if !card_types.is_empty() && !subtypes.is_empty() {
        output.text(" or ");
    }
    append_subtypes(output, subtypes, " or ");
    output.text(" spell that targets a permanent you control");
}

fn append_permanent_attached_to(output: &mut TokenBuilder, predicate: &TargetPredicate) {
    let (required_subtypes, attached_to_types, controller) = match predicate {
        TargetPredicate::PermanentAttachedToTypes {
            required_subtypes,
            attached_to_types,
        } => (required_subtypes, attached_to_types, None),
        TargetPredicate::PermanentAttachedToTypesByController {
            required_subtypes,
            attached_to_types,
            controller,
        } => (required_subtypes, attached_to_types, Some(*controller)),
        _ => return,
    };
    append_subtypes(output, required_subtypes, " or ");
    output.text(" attached to a ");
    append_card_types(output, attached_to_types, " or ");
    if let Some(controller) = controller {
        append_attached_controller_relation(output, controller);
    }
}

fn append_attached_controller_relation(
    output: &mut TokenBuilder,
    controller: crate::TargetControllerRelation,
) {
    match controller {
        crate::TargetControllerRelation::Any => {}
        crate::TargetControllerRelation::SourceController => output.text(" you control"),
        crate::TargetControllerRelation::NotSourceController => output.text(" you don't control"),
        crate::TargetControllerRelation::OpponentOfSourceController => {
            output.text(" an opponent controls");
        }
        crate::TargetControllerRelation::ControllerControlsBasicLand(land_type) => {
            append_controller_controls_basic_land(output, land_type);
        }
    }
}

fn append_attacking_or_blocking(output: &mut TokenBuilder) {
    output.text("attacking or blocking creature");
}

fn append_tapped_creature(output: &mut TokenBuilder, controller: crate::TargetControllerRelation) {
    output.text("tapped creature");
    append_tapped_creature_controller(output, controller);
}

fn append_untapped_creature(
    output: &mut TokenBuilder,
    controller: crate::TargetControllerRelation,
) {
    output.text("untapped creature");
    append_tapped_creature_controller(output, controller);
}

fn append_tapped_creature_controller(
    output: &mut TokenBuilder,
    controller: crate::TargetControllerRelation,
) {
    match controller {
        crate::TargetControllerRelation::Any => {}
        crate::TargetControllerRelation::SourceController => output.text(" you control"),
        crate::TargetControllerRelation::NotSourceController => output.text(" you don't control"),
        crate::TargetControllerRelation::OpponentOfSourceController => {
            output.text(" an opponent controls");
        }
        crate::TargetControllerRelation::ControllerControlsBasicLand(land_type) => {
            append_controller_controls_basic_land(output, land_type);
        }
    }
}

fn append_controller_controls_basic_land(
    output: &mut TokenBuilder,
    land_type: crate::BasicLandType,
) {
    output.text(" whose controller controls ");
    output.text(indefinite_article_for_text(land_type.oracle_name()));
    output.text(land_type.oracle_name());
}

fn append_creature_toughness_at_most(
    output: &mut TokenBuilder,
    maximum: i64,
    controller: crate::TargetControllerRelation,
) {
    output.text("creature");
    match controller {
        crate::TargetControllerRelation::Any => {}
        crate::TargetControllerRelation::SourceController => output.text(" you control"),
        crate::TargetControllerRelation::NotSourceController => output.text(" you don't control"),
        crate::TargetControllerRelation::OpponentOfSourceController => {
            output.text(" an opponent controls");
        }
        crate::TargetControllerRelation::ControllerControlsBasicLand(land_type) => {
            append_controller_controls_basic_land(output, land_type);
        }
    }
    output.text(" with toughness ");
    output.token(number(maximum, NumberStyle::Digits));
    output.text(" or less");
}

pub(super) fn append_permanent_characteristics(
    catalog: &DefinitionCatalog,
    output: &mut TokenBuilder,
    predicate: &TargetPredicate,
    plural: bool,
) {
    let TargetPredicate::PermanentCharacteristics {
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
    else {
        unreachable!("called only for permanent-characteristics targets");
    };
    if *nontoken {
        output.text("nontoken ");
    }
    match attacking {
        Some(true) => output.text("attacking "),
        Some(false) => output.text("nonattacking "),
        None => {}
    }
    append_characteristics(
        catalog,
        output,
        &CharacteristicParts {
            required_types,
            required_supertypes,
            required_subtypes,
            required_colors,
            excluded_types,
            excluded_colors,
            excluded_supertypes,
            excluded_subtypes,
            excluded_keywords,
        },
        plural,
    );
    for (index, keyword) in required_keywords.iter().enumerate() {
        output.text(if index == 0 { " with " } else { " and " });
        output.token(RulesTextToken::Keyword(*keyword, TermCase::Lowercase));
    }
    if *controller == crate::TargetControllerRelation::SourceController
        && *owner == crate::TargetOwnerRelation::SourceController
    {
        output.text(" you both own and control");
    } else if *controller == crate::TargetControllerRelation::SourceController {
        output.text(" you control");
    } else if *controller == crate::TargetControllerRelation::NotSourceController {
        output.text(match owner {
            crate::TargetOwnerRelation::Any => " you don't control",
            crate::TargetOwnerRelation::SourceController => " you own and don't control",
            crate::TargetOwnerRelation::OpponentOfSourceController => {
                " an opponent owns and you don't control"
            }
        });
    } else if *controller == crate::TargetControllerRelation::OpponentOfSourceController {
        output.text(" an opponent controls");
    } else if let crate::TargetControllerRelation::ControllerControlsBasicLand(land_type) =
        *controller
    {
        append_controller_controls_basic_land(output, land_type);
    } else if *owner == crate::TargetOwnerRelation::SourceController {
        output.text(" you own");
    } else if *owner == crate::TargetOwnerRelation::OpponentOfSourceController {
        output.text(" an opponent owns");
    }
    for (index, comparison) in comparisons.iter().enumerate() {
        output.text(if index == 0 && required_keywords.is_empty() {
            " with "
        } else {
            " and "
        });
        output.text(match comparison.target {
            crate::TargetCharacteristic::Power => "power",
            crate::TargetCharacteristic::Toughness => "toughness",
        });
        output.text(match comparison.comparison {
            crate::TargetComparison::LessThan => " less than ",
            crate::TargetComparison::LessThanOrEqual => " less than or equal to ",
            crate::TargetComparison::Equal => " equal to ",
            crate::TargetComparison::GreaterThanOrEqual => " greater than or equal to ",
        });
        output.text("this creature's ");
        output.text(match comparison.source {
            crate::TargetCharacteristic::Power => "power",
            crate::TargetCharacteristic::Toughness => "toughness",
        });
    }
    if *exclude_source {
        output.text(" other than this creature");
    }
}

fn append_attacking_source_controller_creature(
    output: &mut TokenBuilder,
    excluded_keywords: &[crate::KeywordAbilityId],
) {
    output.text("creature");
    if !excluded_keywords.is_empty() {
        output.text(" without ");
        for (index, keyword) in excluded_keywords.iter().enumerate() {
            if index != 0 {
                output.text(" or ");
            }
            output.token(RulesTextToken::Keyword(*keyword, TermCase::Lowercase));
        }
    }
    output.text(" that's attacking you");
}

struct CharacteristicParts<'a> {
    required_types: &'a [crate::CardTypeId],
    required_supertypes: &'a [crate::SupertypeId],
    required_subtypes: &'a [crate::SubtypeId],
    required_colors: &'a [crate::ManaColor],
    excluded_types: &'a [crate::CardTypeId],
    excluded_colors: &'a [crate::ManaColor],
    excluded_supertypes: &'a [crate::SupertypeId],
    excluded_subtypes: &'a [crate::SubtypeId],
    excluded_keywords: &'a [crate::KeywordAbilityId],
}

fn append_characteristics(
    catalog: &DefinitionCatalog,
    output: &mut TokenBuilder,
    parts: &CharacteristicParts<'_>,
    plural: bool,
) {
    let CharacteristicParts {
        required_types,
        required_supertypes,
        required_subtypes,
        required_colors,
        excluded_types,
        excluded_colors,
        excluded_supertypes,
        excluded_subtypes,
        excluded_keywords,
    } = *parts;
    for (index, card_type) in excluded_types.iter().enumerate() {
        if index != 0 {
            output.text(", ");
        }
        output.text("non");
        output.token(RulesTextToken::CardType(*card_type, TermCase::Lowercase));
    }
    for (index, color) in excluded_colors.iter().enumerate() {
        if !excluded_types.is_empty() || index != 0 {
            output.text(", ");
        }
        output.text("non");
        output.token(RulesTextToken::Color(*color, TermCase::Lowercase));
    }
    for supertype in excluded_supertypes {
        if !excluded_types.is_empty() || !excluded_colors.is_empty() {
            output.text(", ");
        }
        output.text("non");
        if let Some(entry) = catalog.registries.supertypes.get(*supertype) {
            output.text(entry.external_id.to_lowercase());
        }
    }
    for subtype in excluded_subtypes {
        if !excluded_types.is_empty()
            || !excluded_colors.is_empty()
            || !excluded_supertypes.is_empty()
        {
            output.text(", ");
        }
        output.text("non-");
        output.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
    }
    if !excluded_types.is_empty()
        || !excluded_colors.is_empty()
        || !excluded_supertypes.is_empty()
        || !excluded_subtypes.is_empty()
    {
        output.text(" ");
    }
    for supertype in required_supertypes {
        if let Some(entry) = catalog.registries.supertypes.get(*supertype) {
            output.text(entry.external_id.to_lowercase());
        }
        output.text(" ");
    }
    if !required_subtypes.is_empty() {
        append_subtypes(output, required_subtypes, " ");
        output.text(" ");
    }
    if !required_colors.is_empty() {
        append_canonical_oracle_colors(output, required_colors);
        output.text(" ");
    }
    if required_types.is_empty() {
        output.text("permanent");
    } else {
        append_card_types(output, required_types, " ");
    }
    if plural {
        output.text("s");
    }
    for (index, keyword) in excluded_keywords.iter().enumerate() {
        output.text(if index == 0 {
            " without "
        } else {
            " and without "
        });
        output.token(RulesTextToken::Keyword(*keyword, TermCase::Lowercase));
    }
}

fn append_zone_card(
    output: &mut TokenBuilder,
    card_types: &[crate::CardTypeId],
    required_subtypes: &[crate::SubtypeId],
    zone: AbilityZone,
    source_controller: bool,
    preposition: &str,
) {
    append_subtypes(output, required_subtypes, " ");
    if !required_subtypes.is_empty() {
        output.text(" ");
    }
    append_card_types(output, card_types, " or ");
    if !card_types.is_empty() {
        output.text(" ");
    }
    output.text(format!("card {preposition} "));
    if source_controller {
        output.text("your ");
    } else if zone == AbilityZone::Graveyard {
        output.text("a ");
    } else {
        output.text("the ");
    }
    output.token(RulesTextToken::Zone(zone));
}

pub(super) fn target_zone_card_phrase(
    catalog: &DefinitionCatalog,
    target: &crate::TargetGroupDefinition,
    preposition: &str,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    match &target.predicate {
        TargetPredicate::SourceControllerGraveyardCreatureWithMutate => {
            output.text("creature card with mutate ");
            output.text(preposition);
            output.text(" your graveyard");
        }
        TargetPredicate::SourceControllerZoneCreatureCardsWithAnySubtype { zone, subtypes } => {
            append_subtypes(&mut output, subtypes, " or ");
            output.text(format!(" creature card {preposition} your "));
            output.token(RulesTextToken::Zone(*zone));
        }
        TargetPredicate::SourceControllerZoneCardsWithAnySubtype { zone, subtypes } => {
            append_subtypes(&mut output, subtypes, " and/or ");
            output.text(format!(" card {preposition} your "));
            output.token(RulesTextToken::Zone(*zone));
        }
        TargetPredicate::SourceControllerZoneCardsWithTypesAndManaValue {
            zone,
            card_types,
            maximum_mana_value,
        } => {
            append_card_types(&mut output, card_types, " or ");
            output.text(format!(
                " card with mana value {maximum_mana_value} or less {preposition} your "
            ));
            output.token(RulesTextToken::Zone(*zone));
        }
        TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
            zone,
            card_types,
            required_subtypes,
            maximum_mana_value,
        } => {
            append_zone_card(
                &mut output,
                card_types,
                required_subtypes,
                *zone,
                true,
                preposition,
            );
            output.text(format!(" with mana value {maximum_mana_value} or less"));
        }
        TargetPredicate::SourceControllerZoneCards { zone, card_types } => {
            append_zone_card(&mut output, card_types, &[], *zone, true, preposition);
        }
        TargetPredicate::SourceControllerZoneCardsWithColors {
            zone,
            card_types,
            colors,
        } => {
            append_colors(&mut output, colors);
            output.text(" ");
            append_zone_card(&mut output, card_types, &[], *zone, true, preposition);
        }
        TargetPredicate::ZoneCards {
            zone,
            card_types,
            required_supertypes,
            required_subtypes,
        } => {
            if !required_supertypes.is_empty() {
                let basic = catalog.registries.supertypes.id_for("Basic");
                if basic.is_none_or(|basic| required_supertypes.as_slice() != [basic]) {
                    return Err(RulesTextErrorKind::InvalidProgramShape(
                        "zone-card required supertypes",
                    ));
                }
                output.text("basic ");
            }
            append_zone_card(
                &mut output,
                card_types,
                required_subtypes,
                *zone,
                false,
                preposition,
            );
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "zone-card target group",
            ));
        }
    }
    validate_terms(catalog, output.as_slice())?;
    Ok(output.finish())
}

pub(super) fn append_card_types(
    output: &mut TokenBuilder,
    values: &[crate::CardTypeId],
    separator: &str,
) {
    for (index, value) in values.iter().enumerate() {
        if index != 0 {
            output.text(separator);
        }
        output.token(RulesTextToken::CardType(*value, TermCase::Lowercase));
    }
}

pub(super) fn append_card_type_list(
    output: &mut TokenBuilder,
    values: &[crate::CardTypeId],
    conjunction: &str,
) {
    for (index, value) in values.iter().enumerate() {
        if index != 0 {
            if values.len() == 2 {
                output.text(format!(" {conjunction} "));
            } else if index + 1 == values.len() {
                output.text(format!(", {conjunction} "));
            } else {
                output.text(", ");
            }
        }
        output.token(RulesTextToken::CardType(*value, TermCase::Lowercase));
    }
}

pub(super) fn append_subtypes(
    output: &mut TokenBuilder,
    values: &[crate::SubtypeId],
    separator: &str,
) {
    for (index, value) in values.iter().enumerate() {
        if index != 0 {
            output.text(separator);
        }
        output.token(RulesTextToken::Subtype(*value, TermCase::Canonical));
    }
}

/// Appends the `power/toughness` modifier pair of a pump or penalty effect.
///
/// Oracle text gives a zero modifier the sign of its nonzero partner, so a
/// power penalty reads `-2/-0` rather than `-2/+0`.
pub(super) fn append_power_toughness_modifier(
    output: &mut TokenBuilder,
    power: NumberExpr,
    toughness: NumberExpr,
) {
    let penalty = is_negative(&power) || is_negative(&toughness);
    append_modifier(output, power, penalty);
    output.text("/");
    append_modifier(output, toughness, penalty);
}

fn append_modifier(output: &mut TokenBuilder, expression: NumberExpr, penalty: bool) {
    if penalty && matches!(expression, NumberExpr::Constant(0)) {
        output.text("-0");
    } else {
        output.token(RulesTextToken::Number(NumberToken {
            expression,
            style: NumberStyle::SignedModifier,
        }));
    }
}

fn is_negative(expression: &NumberExpr) -> bool {
    matches!(expression, NumberExpr::Constant(value) if *value < 0)
}

fn append_permanent_type_colors(
    output: &mut TokenBuilder,
    card_types: &[crate::CardTypeId],
    colors: &[crate::ManaColor],
) {
    append_colors(output, colors);
    output.text(" ");
    append_card_type_list(output, card_types, "or");
}

pub(super) fn number(value: i64, style: NumberStyle) -> RulesTextToken {
    RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(value),
        style,
    })
}

fn number_expr(expression: NumberExpr) -> RulesTextToken {
    RulesTextToken::Number(NumberToken {
        expression,
        style: NumberStyle::Digits,
    })
}

pub(super) fn validate_terms(
    catalog: &DefinitionCatalog,
    tokens: &[RulesTextToken],
) -> Result<(), RulesTextErrorKind> {
    let block = super::RulesTextBlock {
        source: super::RulesTextBlockSource::Ability(crate::AbilityDefId::from_index(0)),
        tokens: tokens.to_vec(),
    };
    block.plain_text(catalog).map(|_| ())
}

pub(super) fn activation_prefix(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    activation: &crate::ActivationDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    activation_cost_prefix(catalog, face, activation, &[], &[])
}

pub(super) fn ability_activation_prefix(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let activation = ability
        .activation
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "activated ability definition",
        ))?;
    activation_cost_prefix(
        catalog,
        face,
        activation,
        &ability.additional_costs,
        &ability.active_zones.zones,
    )
}

fn activation_cost_prefix(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    activation: &crate::ActivationDefinition,
    additional_costs: &[crate::AdditionalCostDefinition],
    active_zones: &[crate::AbilityZone],
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    let mut separator = "";
    if let Some(cost) = activation.loyalty_cost {
        output.text(cost.oracle_prefix());
        output.text(": ");
        return Ok(output.finish());
    }
    if super::boast_render::is_boast(activation) {
        output.text("Boast — ");
    }
    if activation.tracking == ActivationTracking::PowerUp {
        output.text("Power-up — ");
    }
    if activation.tracking == ActivationTracking::Exhaust {
        output.text("Exhaust — ");
    }
    if activation.dynamic_mana_cost == Some(crate::ActivationManaCost::Waterbend) {
        output.text("Waterbend ");
    }
    if matches!(
        activation.dynamic_mana_cost,
        Some(
            crate::ActivationManaCost::AttachedObjectManaCost
                | crate::ActivationManaCost::SourceObjectManaCost
                | crate::ActivationManaCost::SourceObjectManaValue
        )
    ) {
        match activation
            .dynamic_mana_cost
            .expect("dynamic activation cost")
        {
            crate::ActivationManaCost::AttachedObjectManaCost => {
                output.text("Pay enchanted creature's mana cost");
                separator = ", ";
            }
            crate::ActivationManaCost::SourceObjectManaValue => {
                output.text("Pay generic mana equal to this card's mana value");
                separator = ", ";
            }
            crate::ActivationManaCost::SourceObjectManaCost => {
                output.text("Pay this card's mana cost");
                separator = ", ";
            }
            crate::ActivationManaCost::Waterbend => unreachable!("handled with registered cost"),
        }
    } else if let Some(cost_id) = activation.mana_cost {
        let cost = catalog
            .cost(cost_id)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "registered activation mana cost",
            ))?;
        if !cost.symbols.is_empty() {
            for symbol in &cost.symbols {
                output.token(RulesTextToken::ManaSymbol(symbol.clone()));
            }
            separator = ", ";
        } else if !activation.taps_source
            && !activation.untaps_source
            && !activation.source_disposition.leaves_battlefield()
            && activation.source_counter_cost.is_none()
            && additional_costs.is_empty()
        {
            output.token(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(0)));
            separator = ", ";
        }
    }
    if let Some(symbol) = activation_cost_order::source_symbol(activation) {
        output.text(separator);
        output.token(symbol);
        separator = ", ";
    }
    let defer_source_disposition = activation_cost_order::source_disposition_after_additional_costs(
        activation.source_disposition,
        activation.source_counter_cost.is_some(),
        additional_costs,
    );
    if !defer_source_disposition {
        activation_cost_order::append_source_disposition(
            catalog,
            face,
            activation.source_disposition,
            active_zones.first().copied(),
            &mut output,
            &mut separator,
        );
    }
    if let Some(counter_cost) = activation.source_counter_cost {
        output.text(separator);
        output.text("Remove ");
        if counter_cost.count == 1 {
            output.text(counter_indefinite_article(counter_cost.counter));
        } else {
            output.token(RulesTextToken::Number(NumberToken {
                expression: NumberExpr::Constant(i64::from(counter_cost.count)),
                style: NumberStyle::Word,
            }));
            output.text(" ");
        }
        output.token(RulesTextToken::Counter(counter_cost.counter));
        if counter_cost.count != 1 {
            output.text("s");
        }
        output.text(" from ");
        output.extend(object_subject(catalog, face, false));
        separator = ", ";
    }
    for additional_cost in additional_costs {
        if let crate::AdditionalCostDefinition::PutSourceCounters { counter, count } =
            additional_cost
        {
            output.text(separator);
            output.text(if *count == 1 { "Put a " } else { "Put " });
            if *count != 1 {
                output.token(number(i64::from(*count), NumberStyle::Word));
                output.text(" ");
            }
            output.token(RulesTextToken::Counter(*counter));
            output.text(if *count == 1 { " on " } else { "s on " });
            output.extend(object_subject(catalog, face, false));
            separator = ", ";
            continue;
        }
        if *additional_cost == crate::AdditionalCostDefinition::TapAttachedPermanent {
            output.text(separator);
            output.text("Tap ");
            output.extend(attached_subject(catalog, face, false)?);
            separator = ", ";
            continue;
        }
        if let crate::AdditionalCostDefinition::RemoveSourceCounters { counter, count } =
            additional_cost
        {
            output.text(separator);
            output.text("Remove ");
            output.token(RulesTextToken::Number(NumberToken {
                expression: count.clone(),
                style: NumberStyle::Digits,
            }));
            output.text(" ");
            output.token(RulesTextToken::Counter(*counter));
            output.text("s from ");
            output.extend(object_subject(catalog, face, false));
            separator = ", ";
            continue;
        }
        additional_cost::append_activation_cost(
            catalog,
            &mut output,
            activation.source_disposition,
            separator,
            additional_cost,
        )?;
        separator = ", ";
    }
    if defer_source_disposition {
        activation_cost_order::append_source_disposition(
            catalog,
            face,
            activation.source_disposition,
            active_zones.first().copied(),
            &mut output,
            &mut separator,
        );
    }
    if separator.is_empty() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "nonempty activation cost",
        ));
    }
    output.text(": ");
    Ok(output.finish())
}

pub(super) fn additional_cost_tokens(
    catalog: &DefinitionCatalog,
    costs: &[crate::AdditionalCostDefinition],
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    for (index, cost) in costs.iter().enumerate() {
        if index > 0 {
            output.text(", ");
        }
        additional_cost::append(catalog, &mut output, cost)?;
    }
    Ok(output.finish())
}

pub(super) fn append_additional_cost(
    catalog: &DefinitionCatalog,
    output: &mut TokenBuilder,
    cost: &crate::AdditionalCostDefinition,
) -> Result<(), RulesTextErrorKind> {
    let mut cost_output = TokenBuilder::default();
    additional_cost::append(catalog, &mut cost_output, cost)?;
    let mut tokens = cost_output.finish();
    if let Some(RulesTextToken::Text(text)) = tokens.first_mut()
        && let Some(first) = text.chars().next()
    {
        let lower = first.to_ascii_lowercase();
        if lower != first {
            text.replace_range(0..first.len_utf8(), &lower.to_string());
        }
    }
    output.extend(tokens);
    Ok(())
}

pub(super) fn append_spell_additional_costs(
    catalog: &DefinitionCatalog,
    output: &mut TokenBuilder,
    ability: &AbilityDefinition,
) -> Result<(), RulesTextErrorKind> {
    if ability.kind != crate::AbilityKind::Spell || ability.additional_costs.is_empty() {
        return Ok(());
    }
    if super::paid_flash_render::append_prefix(output, ability) {
        return Ok(());
    }
    if super::behold_render::append_prefix(catalog, output, ability)? {
        return Ok(());
    }
    output.text("As an additional cost to cast this spell, ");
    for (index, cost) in ability.additional_costs.iter().enumerate() {
        if index > 0 {
            output.text(", ");
        }
        append_additional_cost(catalog, output, cost)?;
    }
    output.text(".\n");
    Ok(())
}

pub(super) fn indefinite_article(
    catalog: &DefinitionCatalog,
    predicate: &TargetPredicate,
) -> &'static str {
    match predicate {
        TargetPredicate::PermanentTypes(types)
        | TargetPredicate::PermanentTypeColors {
            card_types: types, ..
        }
        | TargetPredicate::PermanentTypesOrSubtypes {
            card_types: types, ..
        } if types
            .first()
            .and_then(|id| catalog.registries.card_types.get(*id))
            .is_some_and(|entry| indefinite_article_for_text(&entry.external_id) == "an ") =>
        {
            "an "
        }
        TargetPredicate::PermanentSubtypes(subtypes)
            if subtypes.len() == 1
                && subtypes
                    .first()
                    .and_then(|subtype| catalog.registries.subtypes.get(*subtype))
                    .is_some_and(|entry| {
                        indefinite_article_for_text(&entry.external_id) == "an "
                    }) =>
        {
            "an "
        }
        _ => "a ",
    }
}

pub(super) fn indefinite_article_for_text(value: &str) -> &'static str {
    if matches!(
        value.as_bytes().first(),
        Some(b'A' | b'E' | b'I' | b'O' | b'U' | b'a' | b'e' | b'i' | b'o' | b'u')
    ) {
        "an "
    } else {
        "a "
    }
}

pub(super) const fn counter_indefinite_article(counter: crate::CounterKind) -> &'static str {
    counter.source_article()
}

pub(super) fn mana_cost_tokens(
    catalog: &DefinitionCatalog,
    cost_id: crate::CostExprId,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let cost = catalog
        .cost(cost_id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "registered mana cost",
        ))?;
    Ok(cost
        .symbols
        .iter()
        .cloned()
        .map(RulesTextToken::ManaSymbol)
        .collect())
}

pub(super) fn activation_suffix(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    activation: &crate::ActivationDefinition,
) -> Vec<RulesTextToken> {
    super::activation_suffix_render::render(catalog, face, activation)
}

pub(super) fn append_activation_timing(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    activation: &crate::ActivationDefinition,
) {
    if activation.loyalty_cost.is_some() {
        return;
    }
    let once = activation.tracking == ActivationTracking::OncePerObject;
    let once_each_turn = activation.tracking == ActivationTracking::OnceEachTurn;
    let at_most_each_turn = match activation.tracking {
        ActivationTracking::AtMostEachTurn(count) => Some(count),
        _ => None,
    };
    let snow_land_type = match activation.tracking {
        ActivationTracking::AtMostEachTurnByControlledSnowBasicLand(land_type) => Some(land_type),
        _ => None,
    };
    if activation.timing == ActivationTiming::Any {
        if once {
            output.text(" Activate only once.");
        } else if once_each_turn {
            output.text(" Activate only once each turn.");
        } else if let Some(count) = at_most_each_turn {
            output.text(" Activate no more than ");
            append_activation_count_limit(output, count);
            output.text(".");
        } else if let Some(land_type) = snow_land_type {
            output.text(" Activate no more times each turn than the number of snow ");
            output.text(land_type.oracle_name());
            output.text("s you control.");
        }
        return;
    }
    output.text(" Activate only ");
    match activation.timing {
        ActivationTiming::Any => unreachable!("unrestricted timing returned above"),
        ActivationTiming::Step {
            step,
            on_activators_turn,
        } => {
            append_step_window(output, step, on_activators_turn);
        }
        ActivationTiming::ControllerTurn => output.text("during your turn"),
        ActivationTiming::Sorcery => output.text("as a sorcery"),
        ActivationTiming::Instant => output.text("as an instant"),
        ActivationTiming::BeforeAttackers => output.text("before attackers are declared"),
        ActivationTiming::ActivatorTurnBeforeAttackers => {
            output.text("during your turn, before attackers are declared");
        }
        ActivationTiming::OpponentTurnBeforeAttackers => {
            output.text("during an opponent's turn, before attackers are declared");
        }
        ActivationTiming::Combat => output.text("during combat"),
        ActivationTiming::ContinuouslyControlledSinceTurnStart => {
            output.text("if you've controlled ");
            output.extend(object_subject(catalog, face, false));
            output.text(" continuously since the beginning of your most recent turn");
        }
    }
    if once {
        output.text(" and only once");
    } else if once_each_turn {
        output.text(" and only once each turn");
    } else if let Some(count) = at_most_each_turn {
        output.text(" and no more than ");
        append_activation_count_limit(output, count);
    }
    output.text(".");
}

fn append_activation_count_limit(output: &mut TokenBuilder, count: u32) {
    if count == 2 {
        output.text("twice each turn");
    } else {
        output.token(number(i64::from(count), NumberStyle::Word));
        output.text(" times each turn");
    }
}

fn append_step_window(
    output: &mut TokenBuilder,
    step: crate::TriggerStep,
    on_activators_turn: bool,
) {
    output.text(if on_activators_turn {
        "during your "
    } else if step == crate::TriggerStep::Upkeep {
        "during any "
    } else {
        "during the "
    });
    output.text(match step {
        crate::TriggerStep::Upkeep => "upkeep",
        crate::TriggerStep::Draw => "draw",
        crate::TriggerStep::BeginningOfCombat => "beginning of combat",
        crate::TriggerStep::DeclareBlockers => "declare blockers",
        crate::TriggerStep::EndOfCombat => "end of combat",
        crate::TriggerStep::End => "end",
        crate::TriggerStep::FirstMainPhase => "first main phase",
        crate::TriggerStep::SecondMainPhase => "second main phase",
        crate::TriggerStep::PostcombatMainPhase => "postcombat main phase",
        crate::TriggerStep::MainPhase => "main phase",
        crate::TriggerStep::Cleanup => "cleanup",
    });
    if !matches!(
        step,
        crate::TriggerStep::FirstMainPhase
            | crate::TriggerStep::SecondMainPhase
            | crate::TriggerStep::PostcombatMainPhase
            | crate::TriggerStep::MainPhase
    ) && (step != crate::TriggerStep::Upkeep || !on_activators_turn)
    {
        output.text(" step");
    }
}

pub(super) fn effect_recipient(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    capitalized: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if let Some(target) = ability.targets.first() {
        let mut output = TokenBuilder::default();
        output.text(if capitalized { "Target " } else { "target " });
        if let TargetPredicate::PermanentTypesOtherThanAttachedObject(types) = &target.predicate
            && ability
                .additional_costs
                .contains(&crate::AdditionalCostDefinition::TapAttachedPermanent)
        {
            append_card_type_list(&mut output, types, "or");
            output.text(" other than the creature tapped this way");
        } else {
            output.extend(target_phrase(catalog, target)?);
        }
        return Ok(output.finish());
    }
    if ability.traits.contains(&AbilityTrait::UsesAttachedObject) {
        return attached_subject(catalog, face, capitalized);
    }
    Ok(source_subject(catalog, face, ability, capitalized))
}

pub(super) fn object_subject(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    capitalized: bool,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.text(if capitalized { "This " } else { "this " });
    if matches!(face.id, crate::AbilityOwner::Token(_)) {
        output.text("token");
        return output.finish();
    }
    if let Some(aura) = catalog.registries.subtypes.id_for("Aura")
        && face.type_line.subtypes.contains(&aura)
    {
        output.token(RulesTextToken::Subtype(aura, TermCase::Canonical));
        return output.finish();
    }
    if let Some(spacecraft) = catalog.registries.subtypes.id_for("Spacecraft")
        && face.type_line.subtypes.contains(&spacecraft)
    {
        output.token(RulesTextToken::Subtype(spacecraft, TermCase::Canonical));
        return output.finish();
    }
    if let Some(equipment) = catalog.registries.subtypes.id_for("Equipment")
        && face.type_line.subtypes.contains(&equipment)
    {
        output.token(RulesTextToken::Subtype(equipment, TermCase::Canonical));
        return output.finish();
    }
    if let Some(card_type) = object_subject_card_type(catalog, face) {
        output.token(RulesTextToken::CardType(card_type, TermCase::Lowercase));
    } else {
        output.text("permanent");
    }
    output.finish()
}

pub(super) fn source_subject(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    capitalized: bool,
) -> Vec<RulesTextToken> {
    if let Some(kind) =
        super::granted_source_render::attached_granted_source_type_id(catalog, face, ability)
    {
        return vec![
            RulesTextToken::Text(if capitalized { "This " } else { "this " }.to_owned()),
            RulesTextToken::CardType(kind, TermCase::Lowercase),
        ];
    }
    if ability
        .traits
        .contains(&AbilityTrait::ShortCardNameSelfReference)
    {
        return vec![RulesTextToken::ShortCardName(face.card_name)];
    }
    if ability
        .traits
        .contains(&AbilityTrait::CardNameSelfReference)
    {
        return vec![RulesTextToken::CardName(face.card_name)];
    }
    object_subject(catalog, face, capitalized)
}

pub(super) fn object_subject_card_type(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
) -> Option<crate::CardTypeId> {
    ["Creature", "Land", "Artifact", "Enchantment"]
        .into_iter()
        .find_map(|name| {
            let id = catalog.registries.card_types.id_for(name)?;
            face.type_line.card_types.contains(&id).then_some(id)
        })
}

pub(super) fn attached_subject(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    capitalized: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let target = attached_aura_target(catalog, face)?;
    let mut output = TokenBuilder::default();
    output.text(if capitalized {
        "Enchanted "
    } else {
        "enchanted "
    });
    match &target.predicate {
        TargetPredicate::CreaturePowerAtMost(_) => output.token(RulesTextToken::CardType(
            attached_target_card_type(catalog, face)?,
            TermCase::Lowercase,
        )),
        TargetPredicate::SourceControllerZoneCards { card_types, .. }
        | TargetPredicate::SourceControllerZoneCardsWithColors { card_types, .. }
        | TargetPredicate::ZoneCards { card_types, .. }
        | TargetPredicate::SourceControllerPermanentTypes(card_types) => {
            append_card_types(&mut output, card_types, " or ");
        }
        TargetPredicate::PermanentCharacteristics { required_types, .. }
            if !required_types.is_empty() =>
        {
            append_card_types(&mut output, required_types, " or ");
        }
        _ => output.extend(target_phrase(catalog, target)?),
    }
    Ok(output.finish())
}

include!("fragments_attached_target.rs");

fn append_permanent_union(
    output: &mut TokenBuilder,
    card_types: &[crate::CardTypeId],
    subtypes: &[crate::SubtypeId],
) {
    let total = card_types.len() + subtypes.len();
    for (index, token) in card_types
        .iter()
        .map(|id| RulesTextToken::CardType(*id, TermCase::Lowercase))
        .chain(
            subtypes
                .iter()
                .map(|id| RulesTextToken::Subtype(*id, TermCase::Canonical)),
        )
        .enumerate()
    {
        if index > 0 {
            output.text(if index + 1 == total {
                if total > 2 { ", or " } else { " or " }
            } else {
                ", "
            });
        }
        output.token(token);
    }
}

pub(super) fn append_card_names(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    names: Option<&crate::card_name_filter::NameFilter>,
) {
    let Some(names) = names else {
        return;
    };
    output.text(if names.exclude {
        " other than "
    } else {
        " named "
    });
    for (index, name) in names.names.iter().enumerate() {
        match (index, names.names.len()) {
            (0, _) => {}
            (1, 2) => output.text(" or "),
            (index, count) if index + 1 == count => output.text(", or "),
            _ => output.text(", "),
        }
        if let Some(name) = catalog.registries.card_names.id_for(name) {
            output.token(RulesTextToken::LiteralCardName(name));
        }
    }
}
