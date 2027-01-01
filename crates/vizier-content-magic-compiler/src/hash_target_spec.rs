use super::program::{hash_number, hash_permanent_types};
use super::{CanonicalHasher, hash_len, hash_mana_color, hash_option_ability_zone, hash_strings};
use crate::TargetSpecPredicate;
use crate::TargetSpecPredicate::{AttackingOrBlockingCreature, BlockingCreature};

#[path = "hash_target_spec_controlled_spell.rs"]
mod controlled_spell;
#[path = "hash_target_spec_extra.rs"]
mod extra;
#[path = "hash_target_spec_zone_characteristics.rs"]
mod zone_characteristics;

/// The values that the predicate of a target reads, by position.
fn hash_inputs(hash: &mut CanonicalHasher, inputs: &[crate::TargetSpecPredicateInput]) {
    hash_len(hash, inputs.len());
    for input in inputs {
        match input {
            crate::TargetSpecPredicateInput::Source => hash.tag(3),
            crate::TargetSpecPredicateInput::Controller => hash.tag(1),
            crate::TargetSpecPredicateInput::Subtype(subtype) => {
                hash.tag(2);
                hash.bytes(subtype.as_bytes());
            }
            crate::TargetSpecPredicateInput::ChosenX => hash.tag(4),
            crate::TargetSpecPredicateInput::EventPlayer => hash.tag(6),
            crate::TargetSpecPredicateInput::EventAmount => hash.tag(7),
            crate::TargetSpecPredicateInput::SourceTimesKicked => hash.tag(12),
            crate::TargetSpecPredicateInput::ControllerGraveyardSize => hash.tag(15),
            crate::TargetSpecPredicateInput::ScaledX { times, plus } => {
                hash.tag(14);
                hash.tag(*times);
                hash.tag(*plus);
            }
            crate::TargetSpecPredicateInput::SourceSuccessor => hash.tag(8),
            crate::TargetSpecPredicateInput::EventSuccessor => hash.tag(13),
            crate::TargetSpecPredicateInput::DefendingPlayer => hash.tag(9),
            crate::TargetSpecPredicateInput::ActivePlayer => hash.tag(10),
            crate::TargetSpecPredicateInput::EventObject(number) => {
                hash.tag(11);
                hash.u32(u32::from(number.tag()));
            }
            crate::TargetSpecPredicateInput::Counted(value) => {
                hash_computed_input(hash, value);
            }
        }
    }
}

pub(crate) fn hash_target_spec_predicate(
    hash: &mut CanonicalHasher,
    predicate: &TargetSpecPredicate,
) {
    if extra::hash(hash, predicate) {
        return;
    }
    match predicate {
        TargetSpecPredicate::SameController(inner) => {
            hash.tag(89);
            hash_target_spec_predicate(hash, inner);
        }
        TargetSpecPredicate::SameOwner(inner) => {
            hash.tag(103);
            hash_target_spec_predicate(hash, inner);
        }
        TargetSpecPredicate::Related { relation, inner } => {
            hash.tag(105);
            hash.tag(relation.tag());
            match relation {
                vizier_content_magic::TargetRelation::TotalAtMost { property, limit } => {
                    hash.tag(property.tag());
                    match limit {
                        vizier_content_magic::TargetLimit::Constant(limit) => {
                            hash.tag(1);
                            hash.i64(i64::from(*limit));
                        }
                        vizier_content_magic::TargetLimit::Input(input) => {
                            hash.tag(2);
                            hash_inputs(hash, std::slice::from_ref(input));
                        }
                    }
                }
                vizier_content_magic::TargetRelation::OtherThanTargets { target_group }
                | vizier_content_magic::TargetRelation::ControlledByTargetPlayer { target_group }
                | vizier_content_magic::TargetRelation::SharesTypeWithTargets {
                    target_group,
                    ..
                }
                | vizier_content_magic::TargetRelation::AttachedToTargets { target_group } => {
                    hash.u32(u32::from(*target_group));
                    if let vizier_content_magic::TargetRelation::SharesTypeWithTargets {
                        listed,
                        ..
                    } = relation
                        && *listed != 0
                    {
                        hash.tag(*listed);
                    }
                }
                vizier_content_magic::TargetRelation::AtMostTargets {
                    target_group,
                    number,
                } => {
                    hash.u32(u32::from(*target_group));
                    hash.tag(number.tag());
                }
                vizier_content_magic::TargetRelation::ExactCount(input) => {
                    hash_inputs(hash, std::slice::from_ref(input));
                }
                vizier_content_magic::TargetRelation::DifferentNames
                | vizier_content_magic::TargetRelation::DifferentControllers
                | vizier_content_magic::TargetRelation::DifferentOwners
                | vizier_content_magic::TargetRelation::DifferentManaValues
                | vizier_content_magic::TargetRelation::DifferentPowers
                | vizier_content_magic::TargetRelation::SharedCardType
                | vizier_content_magic::TargetRelation::SharedCreatureType
                | vizier_content_magic::TargetRelation::OneOfEachCardType
                | vizier_content_magic::TargetRelation::OneOfEachColor
                | vizier_content_magic::TargetRelation::AdditionalPerKick
                | vizier_content_magic::TargetRelation::AtAnnouncement => {}
            }
            hash_target_spec_predicate(hash, inner);
        }
        TargetSpecPredicate::UpToCount { count, inner } => {
            hash.tag(104);
            hash_inputs(hash, std::slice::from_ref(count));
            hash_target_spec_predicate(hash, inner);
        }
        TargetSpecPredicate::KindsMatching { kinds, inputs } => {
            hash.tag(110);
            hash.u32(u32::try_from(kinds.len()).unwrap_or(u32::MAX));
            for (domain, predicate) in kinds {
                hash.tag(domain.predicate_tag());
                vizier_rules::program_hash::hash_predicate(hash, predicate);
            }
            hash_inputs(hash, inputs);
        }
        TargetSpecPredicate::ObjectMatching {
            domain,
            predicate,
            inputs,
        } => {
            hash.tag(domain.predicate_tag());
            vizier_rules::program_hash::hash_predicate(hash, predicate);
            hash_inputs(hash, inputs);
        }
        TargetSpecPredicate::SourceControllerGraveyardCreatureWithMutate => hash.tag(250),
        TargetSpecPredicate::Any => hash.tag(1),
        TargetSpecPredicate::Player => hash.tag(2),
        TargetSpecPredicate::CreatureOrPlaneswalker => hash.tag(70),
        TargetSpecPredicate::PlayerOrPlaneswalker => hash.tag(54),
        TargetSpecPredicate::PlayerAttackedThisTurn => hash.tag(57),
        TargetSpecPredicate::PlayerHolding(program) => {
            hash.tag(109);
            vizier_rules::program_hash::hash_programs(hash, std::slice::from_ref(program.as_ref()));
        }
        TargetSpecPredicate::OpponentPlayer => hash.tag(18),
        TargetSpecPredicate::OpponentPlayerOrPlaneswalker => hash.tag(38),
        TargetSpecPredicate::Spell => hash.tag(3),
        TargetSpecPredicate::Permanent => hash.tag(42),
        TargetSpecPredicate::SpellWithSingleTarget => hash.tag(28),
        TargetSpecPredicate::SpellNoncreature => hash.tag(48),
        TargetSpecPredicate::SpellWithSingleTargetAtChosenXHalfManaValue => hash.tag(55),
        TargetSpecPredicate::OpponentPermanentTypes(types) => {
            hash.tag(255);
            hash.u32(74);
            hash_permanent_types(hash, types);
        }
        TargetSpecPredicate::GiftConditionalSpellTypes(card_types) => {
            hash.tag(255);
            hash.u32(0x6749);
            hash_spell_card_types(hash, card_types);
        }
        TargetSpecPredicate::SpellSubtypes(subtypes) => {
            hash.tag(82);
            hash_strings(hash, subtypes);
        }
        TargetSpecPredicate::SpellCardTypes(card_types) => hash_spell_card_types(hash, card_types),
        TargetSpecPredicate::ActivatedAbilityFromSourceTypes(types) => {
            hash.tag(32);
            hash_permanent_types(hash, types);
        }
        TargetSpecPredicate::PermanentTypes(types) => {
            hash.tag(4);
            hash_permanent_types(hash, types);
        }
        TargetSpecPredicate::SpellType(card_type) => {
            hash.tag(23);
            hash_permanent_types(hash, &[*card_type]);
        }
        TargetSpecPredicate::SpellCharacteristics {
            required_types,
            source_controller_only,
            excluding_abilities_from_other_sources,
        } => {
            hash.tag(26);
            hash_permanent_types(hash, required_types);
            hash.bool(*source_controller_only);
            hash.bool(excluding_abilities_from_other_sources.is_some());
            if let Some((card_type, name)) = excluding_abilities_from_other_sources {
                hash_permanent_types(hash, &[*card_type]);
                hash.bytes(name.as_bytes());
            }
        }
        TargetSpecPredicate::SpellCardTypesTargetingSourceControllerPermanent { .. }
        | TargetSpecPredicate::CreatureBlockingOrBlockedBySource => {
            hash_capability_target(hash, predicate);
        }
        AttackingOrBlockingCreature | BlockingCreature => hash.tag(combat_target_tag(predicate)),
        TargetSpecPredicate::BlockingCreatureControlledBy(controller) => {
            hash.tag(49);
            hash_controller_relation(hash, *controller);
        }
        TargetSpecPredicate::BlockedAttackingCreature => hash.tag(31),
        TargetSpecPredicate::CreatureBlockedBySource => hash.tag(40),
        TargetSpecPredicate::CreatureDealtDamageThisTurn => hash.tag(58),
        TargetSpecPredicate::PermanentEnteredThisTurn { types, tokens_only } => {
            // Provisional semantic tag; allocate with the catalog release.
            hash.tag(93);
            hash_permanent_types(hash, types);
            hash.bool(*tokens_only);
        }
        TargetSpecPredicate::DefendingPlayerCreature => hash.tag(17),
        TargetSpecPredicate::AttackingSourceControllerCreature { excluded_keywords } => {
            hash.tag(39);
            hash_len(hash, excluded_keywords.len());
            for keyword in excluded_keywords {
                hash.i64(keyword.runtime_tag());
            }
        }
        TargetSpecPredicate::DefendingPlayerPermanentTypes(types) => {
            hash.tag(46);
            hash_permanent_types(hash, types);
        }
        TargetSpecPredicate::TappedCreature => hash.tag(6),
        TargetSpecPredicate::TappedCreatureControlledBy(controller) => {
            hash.tag(47);
            hash.tag(controller_relation_tag(*controller));
        }
        TargetSpecPredicate::CreaturePowerAtMost(maximum) => {
            hash.tag(19);
            hash.i64(*maximum);
        }
        TargetSpecPredicate::CreaturePowerToughness { power, toughness } => {
            hash.tag(45);
            hash.i64(*power);
            hash.i64(*toughness);
        }
        TargetSpecPredicate::CreatureToughnessAtMost {
            maximum,
            controller,
        } => hash_creature_toughness_at_most(hash, *maximum, *controller),
        TargetSpecPredicate::PermanentColor(color) => {
            hash.tag(7);
            hash_mana_color(hash, *color);
        }
        TargetSpecPredicate::PermanentColors(colors) => {
            hash.tag(28);
            hash_colors(hash, colors);
        }
        TargetSpecPredicate::PermanentTypeColors { card_types, colors } => {
            hash.tag(33);
            hash_permanent_types(hash, card_types);
            hash_len(hash, colors.len());
            for color in colors {
                hash_mana_color(hash, *color);
            }
        }
        TargetSpecPredicate::PermanentSubtype(subtype) => {
            hash.tag(8);
            hash.bytes(subtype.as_bytes());
        }
        TargetSpecPredicate::PermanentSubtypes(subtypes) => {
            hash.tag(25);
            hash_len(hash, subtypes.len());
            for subtype in subtypes {
                hash.bytes(subtype.as_bytes());
            }
        }
        TargetSpecPredicate::PermanentTypesOrSubtypes { .. } => unreachable!("hashed above"),
        TargetSpecPredicate::PermanentWithoutSubtype(subtype) => {
            hash.tag(13);
            hash.bytes(subtype.as_bytes());
        }
        TargetSpecPredicate::ActivePlayerContinuousCreatureWithoutSubtype(subtype) => {
            hash.tag(20);
            hash.bytes(subtype.as_bytes());
        }
        TargetSpecPredicate::PermanentCharacteristics { .. } => {
            hash_permanent_characteristics(hash, predicate);
        }
        TargetSpecPredicate::WhiteEnchantmentWithoutCumulativeUpkeep => hash.tag(41),
        TargetSpecPredicate::PermanentWithoutKeyword {
            required_types,
            keyword,
        } => {
            hash.tag(34);
            hash_permanent_types(hash, required_types);
            hash.i64(keyword.runtime_tag());
        }
        TargetSpecPredicate::SourceControllerPermanentTypes(types) => {
            hash.tag(22);
            hash_permanent_types(hash, types);
        }
        TargetSpecPredicate::PermanentAttachedToTypes {
            required_subtypes,
            attached_to_types,
        } => {
            hash.tag(27);
            hash_strings(hash, required_subtypes);
            hash_permanent_types(hash, attached_to_types);
        }
        TargetSpecPredicate::PermanentAttachedToTypesByController {
            required_subtypes,
            attached_to_types,
            controller,
        } => {
            hash.tag(50);
            hash_strings(hash, required_subtypes);
            hash_permanent_types(hash, attached_to_types);
            hash_controller_relation(hash, *controller);
        }
        TargetSpecPredicate::SpellColors(colors) => {
            hash.tag(9);
            // Preserve published singleton hashes. Mana color tags start at one.
            if let [color] = colors.as_slice() {
                hash_mana_color(hash, *color);
            } else {
                hash.tag(0);
                hash_colors(hash, colors);
            }
        }
        TargetSpecPredicate::SpellTargetingSource => hash.tag(30),
        TargetSpecPredicate::SpellOrPermanent => hash.tag(10),
        TargetSpecPredicate::SpellOrPermanentColor(color) => {
            hash.tag(12);
            hash_mana_color(hash, *color);
        }
        TargetSpecPredicate::SpellOrPermanentColorConditional(color) => {
            hash.tag(35);
            hash_mana_color(hash, *color);
        }
        TargetSpecPredicate::SpellOrCreatureColor(color) => {
            hash.tag(34);
            hash_mana_color(hash, *color);
        }
        TargetSpecPredicate::SourceControllerZoneCardsWithColors {
            zone,
            card_types,
            colors,
        } => hash_source_controller_zone_cards_with_colors(hash, *zone, card_types, colors),
        TargetSpecPredicate::ZoneCards { .. } => hash_zone_cards_from_predicate(hash, predicate),
        TargetSpecPredicate::ZonePermanentCards {
            zone,
            required_subtypes,
        } => {
            hash.tag(88);
            hash_option_ability_zone(hash, Some(*zone));
            hash_strings(hash, required_subtypes);
        }
        TargetSpecPredicate::TargetPlayerZoneCards {
            zone,
            card_types,
            player_target_group,
        } => hash_target_player_zone_cards(hash, *zone, card_types, *player_target_group),
        predicate @ (TargetSpecPredicate::SourceControllerZoneCards { .. }
        | TargetSpecPredicate::SourceControllerZoneCreatureCardsWithAnySubtype {
            ..
        }
        | TargetSpecPredicate::SourceControllerZoneCardsWithAnySubtype { .. }
        | TargetSpecPredicate::SourceControllerZoneCardsWithTypesAndManaValue {
            ..
        }
        | TargetSpecPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
            ..
        }) => zone_characteristics::hash(hash, predicate),
        TargetSpecPredicate::CapturedCombatDamageGraveyardSpell => hash.tag(83),
        TargetSpecPredicate::AnteCard => hash.tag(16),
        _ => unreachable!("additional target predicates are hashed before dispatch"),
    }
}

fn combat_target_tag(predicate: &TargetSpecPredicate) -> u8 {
    if matches!(predicate, TargetSpecPredicate::AttackingOrBlockingCreature) {
        59
    } else {
        5
    }
}

fn hash_capability_target(hash: &mut CanonicalHasher, predicate: &TargetSpecPredicate) {
    match predicate {
        TargetSpecPredicate::SpellCardTypesTargetingSourceControllerPermanent {
            card_types,
            aura,
        } => {
            hash.tag(61);
            hash_strings(hash, card_types);
            hash.bool(*aura);
        }
        TargetSpecPredicate::CreatureBlockingOrBlockedBySource => hash.tag(62),
        _ => unreachable!("called only for capability target predicates"),
    }
}

fn hash_zone_cards_from_predicate(hash: &mut CanonicalHasher, predicate: &TargetSpecPredicate) {
    let TargetSpecPredicate::ZoneCards {
        zone,
        card_types,
        required_supertypes,
        required_subtypes,
    } = predicate
    else {
        unreachable!("called only for zone card targets");
    };
    hash_zone_cards(
        hash,
        *zone,
        card_types,
        required_supertypes,
        required_subtypes,
    );
}

fn hash_target_player_zone_cards(
    hash: &mut CanonicalHasher,
    zone: crate::AbilityZone,
    card_types: &[crate::PermanentType],
    player_target_group: u16,
) {
    hash.tag(24);
    hash_option_ability_zone(hash, Some(zone));
    hash_permanent_types(hash, card_types);
    hash.u32(u32::from(player_target_group));
}

fn hash_zone_cards(
    hash: &mut CanonicalHasher,
    zone: crate::AbilityZone,
    card_types: &[crate::PermanentType],
    required_supertypes: &[String],
    required_subtypes: &[String],
) {
    hash.tag(23);
    hash_option_ability_zone(hash, Some(zone));
    hash_permanent_types(hash, card_types);
    if !required_supertypes.is_empty() {
        hash_strings(hash, required_supertypes);
    }
    if !required_subtypes.is_empty() {
        hash_strings(hash, required_subtypes);
    }
}

fn hash_controller_relation(
    hash: &mut CanonicalHasher,
    controller: crate::TargetSpecControllerRelation,
) {
    hash.tag(controller_relation_tag(controller));
}

fn controller_relation_tag(controller: crate::TargetSpecControllerRelation) -> u8 {
    match controller {
        crate::TargetSpecControllerRelation::Any => 1,
        crate::TargetSpecControllerRelation::SourceController => 2,
        crate::TargetSpecControllerRelation::OpponentOfSourceController => 3,
        crate::TargetSpecControllerRelation::NotSourceController => 4,
        crate::TargetSpecControllerRelation::ControllerControlsBasicLand(land_type) => {
            4 + land_type.runtime_bit()
        }
    }
}

fn hash_creature_toughness_at_most(
    hash: &mut CanonicalHasher,
    maximum: i64,
    controller: crate::TargetSpecControllerRelation,
) {
    hash.tag(44);
    hash.i64(maximum);
    hash.tag(controller_relation_tag(controller));
}

/// Hashes a color list in its stored order, which rules text renders directly.
fn hash_colors(hash: &mut CanonicalHasher, colors: &[crate::ManaColor]) {
    hash_len(hash, colors.len());
    for color in colors {
        hash_mana_color(hash, *color);
    }
}

fn hash_source_controller_zone_cards_with_colors(
    hash: &mut CanonicalHasher,
    zone: crate::AbilityZone,
    card_types: &[crate::PermanentType],
    colors: &[crate::ManaColor],
) {
    hash.tag(29);
    hash_option_ability_zone(hash, Some(zone));
    hash_permanent_types(hash, card_types);
    hash_colors(hash, colors);
}

fn hash_numeric_comparison(
    hash: &mut CanonicalHasher,
    comparison: &crate::TargetSpecNumericComparison,
) {
    if comparison.role == crate::TargetSpecObjectRole::Spell
        && comparison.required_types.is_empty()
        && comparison.value == crate::TargetSpecNumericValue::ManaValue
        && comparison.comparison == crate::TargetSpecComparison::Equal
    {
        hash.tag(15);
        hash_number(hash, Some(&comparison.operand));
    } else {
        hash.tag(26);
        hash.tag(match comparison.role {
            crate::TargetSpecObjectRole::Spell => 1,
            crate::TargetSpecObjectRole::Permanent => 2,
        });
        hash_permanent_types(hash, &comparison.required_types);
        match comparison.value {
            crate::TargetSpecNumericValue::ManaValue => hash.tag(1),
            crate::TargetSpecNumericValue::Power => hash.tag(2),
            crate::TargetSpecNumericValue::Toughness => hash.tag(4),
            crate::TargetSpecNumericValue::Counter(kind) => {
                hash.tag(3);
                hash.tag(kind.tag());
            }
        }
        hash.tag(match comparison.comparison {
            crate::TargetSpecComparison::LessThan => 1,
            crate::TargetSpecComparison::LessThanOrEqual => 2,
            crate::TargetSpecComparison::Equal => 3,
            crate::TargetSpecComparison::GreaterThanOrEqual => 4,
        });
        hash_number(hash, Some(&comparison.operand));
    }
}

fn hash_permanent_characteristics(hash: &mut CanonicalHasher, predicate: &TargetSpecPredicate) {
    let TargetSpecPredicate::PermanentCharacteristics {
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
        unreachable!("permanent characteristics hash helper received another predicate");
    };
    hash.tag(14);
    hash_permanent_types(hash, required_types);
    if !required_supertypes.is_empty() {
        hash.tag(59);
        hash_strings(hash, required_supertypes);
    }
    hash_strings(hash, required_subtypes);
    hash_len(hash, required_keywords.len());
    for keyword in required_keywords {
        hash.i64(keyword.runtime_tag());
    }
    if !required_colors.is_empty() || !excluded_keywords.is_empty() {
        hash.tag(42);
        hash_len(hash, required_colors.len());
        for color in required_colors {
            hash_mana_color(hash, *color);
        }
        hash_len(hash, excluded_keywords.len());
        for keyword in excluded_keywords {
            hash.i64(keyword.runtime_tag());
        }
    }
    hash_permanent_types(hash, excluded_types);
    hash_len(hash, excluded_colors.len());
    for color in excluded_colors {
        hash_mana_color(hash, *color);
    }
    hash_strings(hash, excluded_subtypes);
    // Preserve existing predicate hashes while extending the typed constraint.
    if !excluded_supertypes.is_empty() {
        hash.tag(43);
        hash_strings(hash, excluded_supertypes);
    }
    hash.tag(controller_relation_tag(*controller));
    hash.tag(match owner {
        crate::TargetSpecOwnerRelation::Any => 1,
        crate::TargetSpecOwnerRelation::SourceController => 2,
        crate::TargetSpecOwnerRelation::OpponentOfSourceController => 3,
    });
    hash.bool(*nontoken);
    hash.bool(attacking.is_some());
    if let Some(attacking) = attacking {
        hash.bool(*attacking);
    }
    hash.bool(*exclude_source);
    hash_len(hash, comparisons.len());
    for comparison in comparisons {
        hash.tag(match comparison.target {
            crate::TargetSpecCharacteristic::Power => 1,
            crate::TargetSpecCharacteristic::Toughness => 2,
        });
        hash.tag(match comparison.comparison {
            crate::TargetSpecComparison::LessThan => 1,
            crate::TargetSpecComparison::LessThanOrEqual => 2,
            crate::TargetSpecComparison::Equal => 3,
            crate::TargetSpecComparison::GreaterThanOrEqual => 4,
        });
        hash.tag(match comparison.source {
            crate::TargetSpecCharacteristic::Power => 1,
            crate::TargetSpecCharacteristic::Toughness => 2,
        });
    }
}

fn hash_spell_card_types(hash: &mut CanonicalHasher, card_types: &[String]) {
    hash.tag(24);
    hash_len(hash, card_types.len());
    for card_type in card_types {
        hash.bytes(card_type.as_bytes());
    }
}

/// The bytes of one computed bound of a predicate.
pub(crate) fn hash_computed_input(
    hash: &mut CanonicalHasher,
    value: &vizier_content_magic::StaticContributionValue<vizier_rules::Program>,
) {
    hash.tag(5);
    vizier_rules::program_hash::hash_programs(hash, std::slice::from_ref(&value.program));
    hash.u32(u32::from(value.register));
}
