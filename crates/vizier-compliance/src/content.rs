use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use vizier_content_magic::{
    AbilityAst, CardCompilerInput, CardFaceSource, CardSource, CounterPaymentSpec, EffectRecipient,
    EffectSpec, ManaColor, ManaCostExpr, ManaKind as ContentManaKind, ManaSpendRestrictionSpec,
    ManaSymbol, NumberExpr, NumberVariable, PermanentSelector, PermanentType, SetTappedRecipient,
    StaticControllerScope, StaticObjectRelation, StaticPermanentSelector, StructuredAbility,
    TargetSpecComparison, TargetSpecNumericComparison, TargetSpecNumericValue,
    TargetSpecObjectRole, TargetSpecPredicate, ZoneMoveDestination,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use crate::ComplianceError;
#[cfg(test)]
#[path = "player_view_bolster_oracle_tests.rs"]
pub(crate) mod bolster_oracle_tests;
#[cfg(test)]
#[path = "deathtouch_keyword_tests.rs"]
mod deathtouch_keyword_tests;
#[cfg(test)]
#[path = "infect_keyword_tests.rs"]
mod infect_keyword_tests;
#[cfg(test)]
#[path = "job_select_tests.rs"]
pub(crate) mod job_select_tests;
#[cfg(test)]
#[path = "targeted_damage_tests.rs"]
mod targeted_damage_tests;
use crate::content_support::{
    ability_ordinal, activated_banding_grant, activation_source_disposition, boolean_operand,
    color_symbols, composed_mana, integer_operand, keyword_name, local_oracle_id, mana_symbol,
    nonnegative_number_expr_operand, number_expr_operand, positive_i64_operand,
    positive_u32_operand, rule_key_operand, title_case,
};

const POWER_BASED_TRAMPLE: &str = "power_based_trample_and_delayed_destroy_if_attacked";

mod activated;
mod activated_keyword_choice;
mod aura;
mod basic_land;
#[cfg(test)]
mod batch_optional_payments_tests;
mod clockwork;
mod combat_modification;
mod copy;
mod cost;
mod delayed_draw;
mod discard;
mod fastbond;
mod fight_spell;
mod fireball;
mod forced_mana_transfer;
mod gaea;
mod hand_reset;
mod library_search;
mod life_paid_mana;
mod living_artifact;
mod mana;
use mana::structured_mana;
mod modal;
mod ordered_zone_move;
#[cfg(test)]
mod pack;
mod prevention;
mod prototype;
mod restriction;
mod scavenging;
mod scry;
mod special_spell;
mod spell_composed;
mod static_ability;
mod static_selector;
mod stored_integer;
mod surveil;
mod target_movement;
mod token;
mod trigger;
mod trigger_attack_pump;
mod trigger_enters_pump_target;
mod trigger_spell_cast;
mod turn_damage;
mod volcanic;

use spell_composed::{
    attacking_mass_damage, damage as damage_spell_ast, mass_damage as mass_damage_ast,
    pump as pump_spell_ast, targeted as targeted_spell, targeted_with as targeted_spell_with,
    untargeted as spell_without_targets,
};

#[path = "content/variant_emblems.rs"]
mod variant_emblems;
pub use variant_emblems::with_variant_emblem_templates;

const BASE_CARDS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/vertical-slice.jsonl"
));
const MENTOR_FOUNDATION_EXEMPLARS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/mentor-foundation-exemplars.jsonl"
));
const MODAL_DRAW_EXEMPLARS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/modal-draw-exemplars.jsonl"
));
const CREATURE_TYPE_ENTRY_EXEMPLARS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/creature-type-entry-exemplars.jsonl"
));
const FLIP_FOUNDATION_EXEMPLAR: &str =
    include_str!("../../../fixtures/cards/flip-foundation-exemplar.jsonl");
const FLIP_FOUNDATION_CARDS: &str = include_str!("../../../fixtures/cards/foundation-flip.jsonl");
const CRAFT_FOUNDATION_CARDS: &str = concat!(
    include_str!("../../../fixtures/cards/foundation-craft.jsonl"),
    "\n",
    include_str!("../../../fixtures/cards/foundation-craft-activated.jsonl")
);
const DAY_NIGHT_FOUNDATION_CARDS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/foundation-day-night.jsonl"
));
const MELD_EXEMPLAR_CARDS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/foundation-meld-exemplars.jsonl"
));
const MELD_FOUNDATION_CARDS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/foundation-meld.jsonl"
));
const UPKEEP_TRANSFORM_FOUNDATION_CARDS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/foundation-upkeep-transform.jsonl"
));
const TRANSFORM_FOUNDATION_CARDS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/foundation-transform.jsonl"
));
const PHYREXIAN_COST_FOUNDATION_CARDS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/phyrexian-cost-foundation.jsonl"
));
const REPLICATE_FOUNDATION_EXEMPLARS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/replicate.jsonl"
));
const SAGA_FOUNDATION_CARDS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/foundation-saga.jsonl"
));
const ADVENTURE_FOUNDATION_CARDS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/adventure-foundation.jsonl"
));
const DISTURB_FOUNDATION_CARDS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/foundation-disturb.jsonl"
));
const CARD_SET_CANDIDATES: &str =
    include_str!(concat!(env!("OUT_DIR"), "/card-set-candidates.jsonl"));
const ALLIANCE_FOUNDATION_CANDIDATES: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/alliance-foundation.jsonl"
));
const DESCEND_FOUNDATION_EXEMPLARS: &str =
    include_str!("../../../fixtures/cards/descend-foundation-exemplars.jsonl");
const EXPLOIT_FOUNDATION_EXEMPLARS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/exploit-foundation-exemplars.jsonl"
));
const ECHO_FOUNDATION_CANDIDATES: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/echo-foundation.jsonl"
));
const WARD_FOUNDATION_CANDIDATES: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/ward-foundation.jsonl"
));
const LEARN_FOUNDATION_CANDIDATES: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/learn-foundation-candidates.jsonl"
));
const PLANESWALKER_FOUNDATION_CANDIDATES: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/planeswalker-foundation.jsonl"
));
#[cfg(test)]
pub(crate) fn supported_source() -> &'static str {
    static SOURCE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    SOURCE.get_or_init(|| {
        std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/cards/supported-playtest.jsonl"
        ))
        .expect("read supported playtest card sources")
    })
}
const WARP_FOUNDATION_CANDIDATES: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/warp-foundation.jsonl"
));
const CASTING_FOUNDATION_EXEMPLARS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/casting-foundation-exemplars.jsonl"
));
const SOURCE_COMBAT_COUNTER_EXEMPLARS: &str =
    include_str!("../../../fixtures/cards/source-combat-counter-exemplars.jsonl");
#[path = "content/foundation_exemplars.rs"]
mod foundation_exemplars;
const SOULBOND_FOUNDATION_EXEMPLARS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/soulbond-foundation-exemplars.jsonl"
));
const MAXIMUM_ACTIVATION_MANA_SYMBOLS: u32 = 1_024;

#[cfg(test)]
pub(crate) use pack::{
    CasePackCompiler, FIXTURE_BASIC_LANDS, FixturePackKey, compile_case_pack, compile_fixture_pack,
    compile_local_definitions,
};

#[path = "content/oracle_pack.rs"]
pub(crate) mod oracle_pack;

#[path = "content/match_pack.rs"]
pub(crate) mod match_pack;

fn pack_error(error: &impl std::fmt::Display) -> ComplianceError {
    ComplianceError::invalid(format!("compile local card overlay: {error}"))
}

include!("content_sources.rs");

#[path = "content/candidate_sources.rs"]
mod candidates;
use candidates::candidate_sources;

fn local_card_input(
    definition: &proto::LocalDefinition,
) -> Result<CardCompilerInput, ComplianceError> {
    let Some(proto::local_definition::Kind::Card(card)) = &definition.kind else {
        return Err(ComplianceError::unsupported(
            "the Vizier adapter currently compiles local card definitions only",
        ));
    };
    let type_line = type_line(card);
    let normal_cost = card
        .mana_cost
        .as_ref()
        .map(mana_cost)
        .transpose()?
        .unwrap_or_default();
    let keywords = card
        .abilities
        .iter()
        .flat_map(|ability| ability.keywords.iter())
        .map(|keyword| keyword_name(keyword))
        .collect::<Vec<_>>();
    let oracle_text = card
        .abilities
        .iter()
        .find_map(|ability| ability.label.strip_prefix("oracle-text:"));
    let costed_keyword_text = card
        .abilities
        .iter()
        .filter_map(|ability| {
            let keyword = ability
                .keywords
                .iter()
                .find_map(|keyword| match keyword.as_str() {
                    "flashback" => Some("Flashback"),
                    "madness" => Some("Madness"),
                    "miracle" => Some("Miracle"),
                    "foretell" => Some("Foretell"),
                    _ => None,
                })?;
            Some((keyword, ability.activation_mana_cost.as_ref()?))
        })
        .map(|(keyword, cost)| mana_cost(cost).map(|cost| format!("{keyword} {cost}")))
        .collect::<Result<Vec<_>, _>>()?
        .join("\n");
    let prepare_field = |key: &str| {
        card.abilities
            .iter()
            .find_map(|ability| ability.label.strip_prefix(key))
    };
    let prepare_face = match (
        prepare_field("prepare_name:"),
        prepare_field("prepare_mana_cost:"),
        prepare_field("prepare_type:"),
        prepare_field("prepare_oracle_text:"),
    ) {
        (None, None, None, None) => None,
        (Some(name), Some(mana), Some(typ), Some(text)) => Some((name, mana, typ, text)),
        _ => {
            return Err(ComplianceError::invalid(
                "prepare face requires name, mana cost, type, and Oracle text",
            ));
        }
    };
    let has_type = |name: &str| {
        card.card_types
            .iter()
            .any(|card_type| card_type.eq_ignore_ascii_case(name))
    };
    let mut source = CardSource {
        id: None,
        local_id: None,
        oracle_id: local_oracle_id(&definition.alias),
        name: card.name.clone(),
        original_set_codes: Vec::new(),
        layout: if card.subtypes.iter().any(|subtype| subtype == "Case") {
            "case"
        } else if card.subtypes.iter().any(|subtype| subtype == "Class") {
            "class"
        } else if card.subtypes.iter().any(|subtype| subtype == "Saga") {
            "saga"
        } else if has_type("scheme") {
            "scheme"
        } else if has_type("plane") || has_type("phenomenon") {
            "planar"
        } else {
            "normal"
        }
        .to_owned(),
        // Local empty costs mean zero; a separate typed flag expresses no cost.
        mana_cost: if card.nonexistent_mana_cost {
            None
        } else {
            Some(if normal_cost.is_empty() {
                "{0}".to_owned()
            } else {
                normal_cost
            })
        },
        type_line: Some(type_line),
        oracle_text: Some(
            oracle_text
                .map(str::to_owned)
                .or_else(|| (!costed_keyword_text.is_empty()).then_some(costed_keyword_text))
                .unwrap_or_default(),
        ),
        power: card.power.map(|value| value.to_string()),
        toughness: card.toughness.map(|value| value.to_string()),
        loyalty: card.loyalty.map(|value| value.to_string()),
        defense: card.defense.map(|value| value.to_string()),
        keywords,
        produced_mana: None,
        colors: color_symbols(&card.colors)?,
        color_identity: color_symbols(&card.color_identity)?,
        color_indicator: None,
        games: Vec::new(),
        set: None,
        collector_number: None,
        scryfall_uri: None,
        all_parts: Vec::new(),
        card_faces: Vec::new(),
        attraction_light_sets: Vec::new(),
        audit_sidecar: std::collections::BTreeMap::new(),
    };
    if let Some((name, mana, typ, text)) = prepare_face {
        let main = CardFaceSource {
            oracle_id: None,
            name: card.name.clone(),
            mana_cost: source.mana_cost.clone(),
            type_line: source.type_line.clone(),
            oracle_text: source.oracle_text.clone(),
            power: source.power.clone(),
            toughness: source.toughness.clone(),
            loyalty: source.loyalty.clone(),
            defense: source.defense.clone(),
            colors: source.colors.clone(),
            color_indicator: None,
            produced_mana: None,
            audit_sidecar: BTreeMap::new(),
        };
        let spell = CardFaceSource {
            oracle_id: None,
            name: name.to_owned(),
            mana_cost: Some(mana.to_owned()),
            type_line: Some(typ.to_owned()),
            oracle_text: Some(text.to_owned()),
            power: None,
            toughness: None,
            loyalty: None,
            defense: None,
            colors: None,
            color_indicator: None,
            produced_mana: None,
            audit_sidecar: BTreeMap::new(),
        };
        "prepare".clone_into(&mut source.layout);
        source.card_faces = vec![main, spell];
        return Ok(CardCompilerInput::Oracle(source));
    }
    if oracle_text.is_some() {
        if card
            .abilities
            .iter()
            .filter(|ability| !ability.label.starts_with("prepare_"))
            .count()
            != 1
        {
            return Err(ComplianceError::invalid(
                "oracle_text and structured abilities are mutually exclusive",
            ));
        }
        return Ok(CardCompilerInput::Oracle(source));
    }
    if card
        .abilities
        .iter()
        .any(|ability| ability.keywords.iter().any(|keyword| keyword == "foretell"))
    {
        if card.abilities.len() != 1 {
            return Err(ComplianceError::invalid(
                "local foretell subject requires one keyword ability",
            ));
        }
        return Ok(CardCompilerInput::Oracle(source));
    }
    if let [ability] = card.abilities.as_slice()
        && ability.label.starts_with("morph_")
    {
        let cost = ability
            .activation_mana_cost
            .as_ref()
            .ok_or_else(|| ComplianceError::invalid("local morph requires a cost"))?;
        let mut source = source;
        source.oracle_text = Some(format!("Morph {}", mana_cost(cost)?));
        return Ok(CardCompilerInput::Oracle(source));
    }
    Ok(CardCompilerInput::Structured {
        source,
        abilities: structured_abilities(card)?,
    })
}

fn structured_abilities(
    card: &proto::CardDefinition,
) -> Result<Vec<StructuredAbility>, ComplianceError> {
    card.abilities
        .iter()
        .enumerate()
        .filter_map(|(index, ability)| {
            if ability.kind() != proto::AbilityKind::Activated
                && (ability.activation_timing.is_some() || !ability.scheduled_effects.is_empty())
            {
                return Some(Err(ComplianceError::invalid(
                    "activation timing and schedules require an activated ability",
                )));
            }
            match ability.kind() {
                proto::AbilityKind::Static
                    if ability.keywords.iter().any(|word| word == "exalted") =>
                {
                    Some(ability_ordinal(index).map(|ordinal| StructuredAbility {
                        face_index: 0,
                        ordinal,
                        ast: vizier_content_magic::exalted_keyword(),
                    }))
                }
                proto::AbilityKind::Static
                    if ability.keywords.iter().any(|word| word == "prowess") =>
                {
                    Some(ability_ordinal(index).map(|ordinal| StructuredAbility {
                        face_index: 0,
                        ordinal,
                        ast: vizier_content_magic::prowess_keyword(),
                    }))
                }
                proto::AbilityKind::Static if !ability.keywords.is_empty() => None,
                proto::AbilityKind::Static => Some(structured_static(index, ability)),
                proto::AbilityKind::Spell => Some(structured_spell(index, ability)),
                proto::AbilityKind::Activated => Some(activated::structured(index, ability)),
                proto::AbilityKind::Triggered => Some(trigger::structured(index, ability)),
                proto::AbilityKind::Mana => Some(structured_mana(index, ability)),
                proto::AbilityKind::Unspecified => Some(Err(ComplianceError::unsupported(
                    "local ability kind is outside the implemented portable vocabulary",
                ))),
            }
        })
        .collect()
}

fn activation_mana_cost(cost: &proto::ManaCost) -> Result<ManaCostExpr, ComplianceError> {
    let mut symbols = Vec::new();
    for requirement in &cost.requirements {
        let amount = u32::try_from(requirement.amount)
            .ok()
            .filter(|amount| (1..=MAXIMUM_ACTIVATION_MANA_SYMBOLS).contains(amount))
            .ok_or_else(|| {
                ComplianceError::invalid("activation mana amount must be between 1 and 1024")
            })?;
        let symbol = match requirement.kind() {
            proto::ManaKind::Generic => {
                symbols.push(ManaSymbol::Generic(amount));
                continue;
            }
            proto::ManaKind::White => ManaSymbol::Kind(ContentManaKind::White),
            proto::ManaKind::Blue => ManaSymbol::Kind(ContentManaKind::Blue),
            proto::ManaKind::Black => ManaSymbol::Kind(ContentManaKind::Black),
            proto::ManaKind::Red => ManaSymbol::Kind(ContentManaKind::Red),
            proto::ManaKind::Green => ManaSymbol::Kind(ContentManaKind::Green),
            proto::ManaKind::Colorless => ManaSymbol::Kind(ContentManaKind::Colorless),
            proto::ManaKind::Snow => ManaSymbol::Snow,
            proto::ManaKind::Variable => {
                if amount != 1 {
                    return Err(ComplianceError::invalid(
                        "a variable activation cost requires exactly one X symbol",
                    ));
                }
                symbols.push(ManaSymbol::Variable);
                continue;
            }
            proto::ManaKind::Unspecified => {
                return Err(ComplianceError::invalid(
                    "activation mana requirement has no kind",
                ));
            }
        };
        let amount = usize::try_from(amount).map_err(|_| {
            ComplianceError::invalid("activation mana amount does not fit this platform")
        })?;
        let remaining = usize::try_from(MAXIMUM_ACTIVATION_MANA_SYMBOLS)
            .expect("the activation mana bound fits usize")
            .saturating_sub(symbols.len());
        if amount > remaining {
            return Err(ComplianceError::invalid(
                "activation mana cost exceeds 1024 symbols",
            ));
        }
        symbols.extend(std::iter::repeat_n(symbol, amount));
    }
    Ok(ManaCostExpr { symbols })
}

fn structured_static(
    index: usize,
    ability: &proto::AbilityDefinition,
) -> Result<StructuredAbility, ComplianceError> {
    let [operation] = ability.operations.as_slice() else {
        return Err(ComplianceError::invalid(
            "local static ability requires one operation",
        ));
    };
    if let Some(permission) = fastbond::static_ability(index, operation)? {
        return Ok(permission);
    }
    if let Some(copy) = copy::structured_static(index, operation)? {
        return Ok(copy);
    }
    if [
        "enters_tapped",
        "enters_tapped_unless_any_player_life_at_most",
        "enters_choose_basic_land_type",
        "enters_choose_opponent",
        "enters_choose_stored_integer",
        "enters_with_counters",
        "enters_with_variable_counters",
        "static_counter_backed_self_prevention",
        "static_rampage",
        "static_damage_interception",
        "static_protection_from_artifacts",
        "static_protection_from_color",
        "static_attached_protection_from_color",
        "static_attached_blockable_only_by_subtype",
        "static_attached_must_be_blocked_by_all_able",
        "static_attached_can_attack_as_though_no_defender",
        "static_attached_can_attack_as_though_haste",
        "static_basic_land_type",
        "static_attached_chosen_basic_land_type",
        "static_animate_basic_land",
        "static_animate_attached_noncreature_artifact_mana_value",
        "static_attached_keyword_aura_restriction",
        "static_selected_permanent_effects",
        "static_players_skip_untap_steps",
        "static_optional_skip_turn_while_tapped",
        "static_optional_skip_draw_during_draw_step",
        "static_maximum_hand_size",
        "static_effect_discard_may_topdeck",
        "static_cant_lose_for_life_total",
        "static_replace_life_gain_with_draw",
        "enters_lose_controller_life_total",
        "static_power_toughness_equal_to_count",
        "static_define_power_toughness_from_count",
        "static_define_power_toughness",
        "static_attached_power_toughness_half_controller_basic_lands",
        "static_source_power_toughness_while_controller_controls_basic_land",
        "static_graveyard_count_modifier",
        "static_redirect_unblocked_combat_damage_to_self",
        "static_spell_cost_increase",
        "static_morph_cost_increase",
        "static_activated_ability_cost_modifier",
    ]
    .contains(&operation.operation_key.as_str())
    {
        return static_ability::structured(index, operation);
    }
    if let Some(restriction) = restriction::structured(index, operation)? {
        return Ok(restriction);
    }
    if let Some(permission) = static_mana_spend_as(index, operation)? {
        return Ok(permission);
    }
    if operation.operation_key == "static_set_controller_to_source_controller" {
        let [permanent_type] = operation.operands.as_slice() else {
            return Err(ComplianceError::invalid(
                "local static control contribution requires one permanent type",
            ));
        };
        let [permanent_type] = permanent_type_operands(std::slice::from_ref(permanent_type))?
            .try_into()
            .map_err(|_| {
                ComplianceError::invalid(
                    "local static control contribution requires one permanent type",
                )
            })?;
        if !matches!(
            permanent_type,
            PermanentType::Creature | PermanentType::Artifact | PermanentType::Land
        ) {
            return Err(ComplianceError::invalid(
                "local static control contribution must select an attached permanent",
            ));
        }
        return Ok(StructuredAbility {
            face_index: 0,
            ordinal: u32::try_from(index)
                .map_err(|_| ComplianceError::invalid("too many abilities"))?,
            ast: crate::content_support::composed_static(EffectSpec::StaticControl {
                selector: attached_permanent_selector(permanent_type),
            }),
        });
    }
    let [power, toughness, permanent_type, qualifiers @ ..] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "local static power/toughness operation requires a selector",
        ));
    };
    if operation.operation_key != "static_modify_power_toughness" {
        return Err(ComplianceError::unsupported(
            "local static operation is outside the implemented portable vocabulary",
        ));
    }
    let (selector, keyword) = static_selector::power_toughness(permanent_type, qualifiers)?;
    Ok(StructuredAbility {
        face_index: 0,
        ordinal: u32::try_from(index)
            .map_err(|_| ComplianceError::invalid("too many abilities"))?,
        ast: crate::content_support::composed_static(EffectSpec::StaticPowerToughness {
            power: integer_operand(power)?,
            toughness: integer_operand(toughness)?,
            selector,
            keyword,
        }),
    })
}

fn attached_permanent_selector(permanent_type: PermanentType) -> StaticPermanentSelector {
    StaticPermanentSelector {
        permanent_types: vec![permanent_type],
        type_match: vizier_content_magic::StaticTypeMatch::Any,
        excluded_permanent_types: Vec::new(),
        subtypes: Vec::new(),
        supertype: None,
        color: None,
        color_negated: false,
        controller: StaticControllerScope::Any,
        tapped: None,
        source_tapped: None,
        object_filter: None,
        attacking: false,
        blocking: false,
        object_relation: StaticObjectRelation::AttachedToSource,
        predicate: None,
    }
}

fn static_mana_spend_as(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if operation.operation_key != "static_mana_spend_as" {
        return Ok(None);
    }
    let [actual, allowed_as] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "local static mana spend-as permission requires two mana kinds",
        ));
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: u32::try_from(index)
            .map_err(|_| ComplianceError::invalid("too many abilities"))?,
        ast: crate::content_support::composed_static(EffectSpec::StaticManaSpendAs {
            actual: content_mana_kind_operand(actual)?,
            allowed_as: content_mana_kind_operand(allowed_as)?,
        }),
    }))
}

fn structured_spell(
    index: usize,
    ability: &proto::AbilityDefinition,
) -> Result<StructuredAbility, ComplianceError> {
    let [operation] = ability.operations.as_slice() else {
        return Err(ComplianceError::invalid(
            "local spell ability requires one operation",
        ));
    };
    if let Some(ast) = structured_destruction(operation)? {
        return Ok(StructuredAbility {
            face_index: 0,
            ordinal: ability_ordinal(index)?,
            ast,
        });
    }
    if let Some(ast) = supplemental_spell_ast(operation)? {
        return Ok(StructuredAbility {
            face_index: 0,
            ordinal: ability_ordinal(index)?,
            ast,
        });
    }
    let ast = portable_spell_ast(operation)?;
    Ok(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast,
    })
}

fn portable_spell_ast(operation: &proto::TypedOperation) -> Result<AbilityAst, ComplianceError> {
    if let Some(ast) = ordered_zone_move::fixed_target_group(operation)? {
        return Ok(ast);
    }
    if let Some(ast) = special_spell::structured(operation)? {
        return Ok(ast);
    }
    Ok(
        match (
            operation.operation_key.as_str(),
            operation.operands.as_slice(),
        ) {
            ("reassign_defending_blocker", []) => targeted_spell_with(
                TargetSpecPredicate::DefendingPlayerCreature,
                vec![EffectSpec::ReassignCombatBlocks {
                    exchange_attackers: false,
                }],
                None,
                Some(vizier_content_magic::CardCastingRestriction::DeclareBlockersStep),
            ),
            ("force_block_all_attackers", []) => targeted_spell_with(
                TargetSpecPredicate::DefendingPlayerCreature,
                vec![EffectSpec::ForceBlockAllAttackers],
                None,
                Some(vizier_content_magic::CardCastingRestriction::CombatBeforeBlockers),
            ),
            (POWER_BASED_TRAMPLE, []) => combat_modification::structured(),
            ("copy_target_spell", []) => red_target_spell_copy(),
            ("distribute_x_counters_by_opponent_graveyard", [counter, target, creature])
                if rule_key_operand(counter) == Some("plus_one_plus_one")
                    && rule_key_operand(target) == Some("target")
                    && matches!(
                        creature.kind.as_ref(),
                        Some(proto::value::Kind::CardType(value)) if value == "creature"
                    ) =>
            {
                spell_composed::distribute_chosen_x_counters()
            }
            ("deal_damage", operands) => damage_spell_ast(operands)?,
            ("deal_damage_each_opponent", [amount]) => {
                spell_without_targets(vec![EffectSpec::OpponentDamage {
                    amount: NumberExpr::Constant(positive_i64_operand(
                        amount,
                        "local opponent damage amount",
                    )?),
                }])
            }
            ("grant_extra_turn", [controller])
                if rule_key_operand(controller) == Some("source_controller") =>
            {
                spell_without_targets(vec![EffectSpec::GrantExtraTurn])
            }
            ("schedule_draw_next_upkeep", []) => delayed_draw::spell_ast(),
            ("counter_or_destroy_target", [color]) => targeted_spell(
                TargetSpecPredicate::SpellOrPermanentColor(color_operand(color)?),
                vec![EffectSpec::CounterOrDestroyTarget],
            ),
            ("counter_or_destroy_target", [color, mode])
                if rule_key_operand(mode) == Some("conditional") =>
            {
                targeted_spell(
                    TargetSpecPredicate::SpellOrPermanentColorConditional(color_operand(color)?),
                    vec![EffectSpec::CounterOrDestroyTarget],
                )
            }
            ("regenerate_target", []) => targeted_spell(
                TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
                vec![EffectSpec::Regenerate {
                    recipient: EffectRecipient::Target,
                    rider: None,
                }],
            ),
            ("deal_damage_each", operands) if matches!(operands.len(), 4 | 5) => {
                mass_damage_ast(operands)?
            }
            ("deal_damage_each", [amount, attacking])
                if rule_key_operand(attacking) == Some("attacking_creature") =>
            {
                attacking_mass_damage(amount)?
            }
            ("exile_target_gain_life_equal_power", [card_type]) => {
                if permanent_type_operand(card_type)? != PermanentType::Creature {
                    return Err(ComplianceError::unsupported(
                        "local compound exile target must be a creature",
                    ));
                }
                targeted_spell(
                    TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
                    vec![EffectSpec::ExileTargetGainLifeEqualPower],
                )
            }
            ("move_target", [destination, source, selector @ ..])
                if rule_key_operand(source) == Some("source_controller_graveyard")
                    && !selector.is_empty() =>
            {
                target_movement::graveyard_move_spell_ast(destination, selector)?
            }
            ("move_target", [destination, permanent_types @ ..]) if !permanent_types.is_empty() => {
                targeted_spell(
                    TargetSpecPredicate::PermanentTypes(permanent_type_operands(permanent_types)?),
                    vec![EffectSpec::Primitive(
                        vizier_content_magic::EffectPrimitive::MoveTarget(
                            zone_move_destination_operand(destination)?.into(),
                        ),
                    )],
                )
            }
            ("pump_until_end_of_turn", operands) => pump_spell_ast(operands)?,
            ("set_all_room_doors", [unlock]) => targeted_spell(
                TargetSpecPredicate::PermanentSubtype("Room".to_owned()),
                vec![EffectSpec::RoomDoorChange {
                    selection: vizier_content_magic::RoomUnlock::Both,
                    unlock: boolean_operand(unlock)?,
                    recipient: EffectRecipient::Target,
                }],
            ),
            ("grant_keyword_until_end_of_turn", [keyword])
                if rule_key_operand(keyword) == Some("flying") =>
            {
                targeted_spell_with(
                    TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
                    vec![EffectSpec::GrantKeyword {
                        keyword: vizier_content_magic::GrantedKeyword::Flying,
                        recipient: EffectRecipient::Target,
                    }],
                    Some(vizier_content_magic::EffectDuration::UntilEndOfTurn),
                    None,
                )
            }
            ("set_color", [color]) => targeted_spell(
                TargetSpecPredicate::SpellOrPermanent,
                vec![EffectSpec::SetColor(color_operand(color)?)],
            ),
            ("draw_cards", [count]) => spell_composed::draw(count, true)?,
            ("controller_draw", [count]) => spell_composed::draw(count, false)?,
            ("cantrip", operands) => spell_composed::cantrip(operands)?,
            ("scry", [count]) => spell_without_targets(vec![scry::effect(count)?]),
            ("surveil", [count]) => spell_without_targets(vec![surveil::effect(count)?]),
            ("gain_life", [amount]) => targeted_spell(
                TargetSpecPredicate::Player,
                vec![EffectSpec::Primitive(
                    vizier_content_magic::EffectPrimitive::LifeGain {
                        amount: number_expr_operand(amount)?,
                        recipient: EffectRecipient::Target,
                    },
                )],
            ),
            ("add_controller_mana", operands) => controller_mana_spell_ast(operands)?,
            ("deal_damage_each", _) => {
                return Err(ComplianceError::invalid(
                    "local mass damage requires amount, recipient, keyword filter, and player scope",
                ));
            }
            ("move_target", _) => {
                return Err(ComplianceError::invalid(
                    "local move-target operation requires a destination and one or more card types",
                ));
            }
            ("exile_target_gain_life_equal_power", _) => {
                return Err(ComplianceError::invalid(
                    "local compound exile requires one creature card type",
                ));
            }
            ("grant_keyword_until_end_of_turn", _) => {
                return Err(ComplianceError::invalid(
                    "local keyword grant requires one supported keyword",
                ));
            }
            ("set_color", _) => {
                return Err(ComplianceError::invalid(
                    "local set-color operation requires one color",
                ));
            }
            ("draw_cards", _) => {
                return Err(ComplianceError::invalid(
                    "local draw operation requires one count",
                ));
            }
            ("gain_life", _) => {
                return Err(ComplianceError::invalid(
                    "local life-gain operation requires one amount",
                ));
            }
            ("grant_extra_turn", _) => {
                return Err(ComplianceError::invalid(
                    "local extra-turn spell requires source_controller",
                ));
            }
            _ => {
                return Err(ComplianceError::unsupported(
                    "local spell operation is outside the implemented portable vocabulary",
                ));
            }
        },
    )
}

fn controller_mana_spell_ast(operands: &[proto::Value]) -> Result<AbilityAst, ComplianceError> {
    let [kind, amount] = operands else {
        return Err(ComplianceError::invalid(
            "local mana spell requires one kind and one positive count",
        ));
    };
    let kind = mana_kind_operand(kind)?;
    let amount = positive_u32_operand(amount, "local mana amount")?;
    Ok(spell_without_targets(vec![EffectSpec::Primitive(
        vizier_content_magic::EffectPrimitive::ProduceResources {
            choices: vec![vec![
                kind;
                usize::try_from(amount)
                    .expect("bounded mana amount fits usize")
            ]],
            recipient: vizier_content_magic::ResourceRecipient::AbilityController,
            stored_kind: None,
            dynamic_count: None,
            validation: false,
        },
    )]))
}

fn supplemental_spell_ast(
    operation: &proto::TypedOperation,
) -> Result<Option<AbilityAst>, ComplianceError> {
    Ok(aura::structured(operation)?
        .or(fight_spell::structured(operation)?)
        .or(life_paid_mana::structured(operation)?)
        .or(volcanic::structured(operation)?)
        .or(forced_mana_transfer::structured(operation)?)
        .or(structured_counter(operation)?)
        .or(modal::structured(operation)?)
        .or(prevention::structured(operation)?)
        .or(discard::structured(operation)?)
        .or(cost::structured_sacrifice_for_mana(operation)?)
        .or(fireball::structured(operation)?)
        .or(hand_reset::structured(operation)?)
        .or(library_search::structured(operation)?)
        .or(turn_damage::structured(operation)?)
        .or(spell_composed::tap_state(operation)?)
        .or(spell_composed::target_player(operation)?)
        .or(ordered_zone_move::structured(operation)?))
}

fn structured_counter(
    operation: &proto::TypedOperation,
) -> Result<Option<AbilityAst>, ComplianceError> {
    if operation.operation_key == "counter_unless_target_controller_pays_chosen_x" {
        if !operation.operands.is_empty() {
            return Err(ComplianceError::invalid(
                "local counter-unless-paid operation takes no operands",
            ));
        }
        return Ok(Some(targeted_spell(
            TargetSpecPredicate::Spell,
            vec![EffectSpec::CounterTargetUnlessControllerPays(
                CounterPaymentSpec::mana(NumberExpr::Variable(NumberVariable::ChosenX), true, true),
            )],
        )));
    }
    if operation.operation_key != "counter_target_spell" {
        return Ok(None);
    }
    let mana_value = match operation.operands.as_slice() {
        [] => None,
        [mana_value] => Some(nonnegative_number_expr_operand(
            mana_value,
            "local counter mana value",
        )?),
        _ => {
            return Err(ComplianceError::invalid(
                "local counter operation takes at most one mana-value operand",
            ));
        }
    };
    Ok(Some(targeted_spell(
        mana_value.map_or(TargetSpecPredicate::Spell, |operand| {
            TargetSpecPredicate::ObjectNumericComparison(TargetSpecNumericComparison {
                role: TargetSpecObjectRole::Spell,
                required_types: Vec::new(),
                value: TargetSpecNumericValue::ManaValue,
                comparison: TargetSpecComparison::Equal,
                operand,
            })
        }),
        vec![EffectSpec::CounterTarget(
            vizier_content_magic::EffectRecipient::Target,
        )],
    )))
}

fn structured_destruction(
    operation: &proto::TypedOperation,
) -> Result<Option<AbilityAst>, ComplianceError> {
    let ast = match (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) {
        ("destroy_target", permanent_types) if !permanent_types.is_empty() => targeted_spell(
            TargetSpecPredicate::PermanentTypes(permanent_type_operands(permanent_types)?),
            vec![destroy_target_effect(true)],
        ),
        ("destroy_target_without_regeneration", [subtype]) => targeted_spell(
            TargetSpecPredicate::PermanentSubtype(target_subtype_operand(subtype)?),
            vec![destroy_target_effect(false)],
        ),
        (
            "destroy_target_without_regeneration",
            [
                selector,
                required_type,
                type_exclusion,
                excluded_type,
                color_exclusion,
                excluded_color,
            ],
        ) if rule_key_operand(selector) == Some("permanent_characteristics")
            && rule_key_operand(type_exclusion) == Some("excluded_card_type")
            && rule_key_operand(color_exclusion) == Some("excluded_color") =>
        {
            targeted_spell(
                TargetSpecPredicate::PermanentCharacteristics {
                    required_types: vec![permanent_type_operand(required_type)?],
                    required_supertypes: Vec::new(),
                    required_subtypes: Vec::new(),
                    required_keywords: Vec::new(),
                    required_colors: Vec::new(),
                    excluded_types: vec![permanent_type_operand(excluded_type)?],
                    excluded_colors: vec![color_operand(excluded_color)?],
                    excluded_supertypes: Vec::new(),
                    excluded_subtypes: Vec::new(),
                    excluded_keywords: Vec::new(),
                    controller: vizier_content_magic::TargetSpecControllerRelation::Any,
                    owner: vizier_content_magic::TargetSpecOwnerRelation::Any,
                    nontoken: false,
                    attacking: None,
                    exclude_source: false,
                    comparisons: Vec::new(),
                },
                vec![destroy_target_effect(false)],
            )
        }
        ("destroy_all", operands) if !operands.is_empty() => {
            spell_without_targets(vec![EffectSpec::DestroyAll {
                selector: permanent_selector_operands(operands)?,
                regeneration_allowed: true,
            }])
        }
        ("destroy_all_without_regeneration", operands) if !operands.is_empty() => {
            spell_without_targets(vec![EffectSpec::DestroyAll {
                selector: permanent_selector_operands(operands)?,
                regeneration_allowed: false,
            }])
        }
        ("destroy_target" | "destroy_target_without_regeneration", _) => {
            return Err(ComplianceError::invalid(
                "local destroy operation requires one typed selector",
            ));
        }
        ("destroy_all" | "destroy_all_without_regeneration", _) => {
            return Err(ComplianceError::invalid(
                "local destroy-all operation requires one or more typed selectors",
            ));
        }
        _ => return Ok(None),
    };
    Ok(Some(ast))
}

fn destroy_target_effect(regeneration_allowed: bool) -> EffectSpec {
    EffectSpec::DestroyObject {
        recipient: EffectRecipient::Target,
        regeneration_allowed,
    }
}

fn mana_spend_restriction(
    restriction: &proto::ManaSpendRestriction,
) -> Result<ManaSpendRestrictionSpec, ComplianceError> {
    if restriction.predicate_key != "cast_spell" {
        return Err(ComplianceError::unsupported(
            "local mana spend predicate is outside the portable vocabulary",
        ));
    }
    let permanent_type = match restriction.card_type_key.as_str() {
        "artifact" => PermanentType::Artifact,
        "creature" => PermanentType::Creature,
        "enchantment" => PermanentType::Enchantment,
        "land" => PermanentType::Land,
        _ => {
            return Err(ComplianceError::unsupported(
                "local mana spend card type is outside the portable vocabulary",
            ));
        }
    };
    Ok(ManaSpendRestrictionSpec::cast_card_type(
        vizier_content_magic::RegionCardType::Permanent(permanent_type),
    ))
}

fn permanent_type_operands(values: &[proto::Value]) -> Result<Vec<PermanentType>, ComplianceError> {
    let count = values.len();
    let values = values
        .iter()
        .map(permanent_type_operand)
        .collect::<Result<BTreeSet<_>, _>>()?;
    if values.len() != count {
        return Err(ComplianceError::invalid("local card types must be unique"));
    }
    Ok(values.into_iter().collect())
}

fn permanent_type_operand(value: &proto::Value) -> Result<PermanentType, ComplianceError> {
    let Some(proto::value::Kind::CardType(value)) = value.kind.as_ref() else {
        return Err(ComplianceError::invalid(
            "local operation operand must be a card type",
        ));
    };
    match value.as_str() {
        "artifact" => Ok(PermanentType::Artifact),
        "creature" => Ok(PermanentType::Creature),
        "enchantment" => Ok(PermanentType::Enchantment),
        "land" => Ok(PermanentType::Land),
        _ => Err(ComplianceError::unsupported(
            "local destroy card type is outside the implemented portable vocabulary",
        )),
    }
}

fn permanent_selector_operands(
    values: &[proto::Value],
) -> Result<PermanentSelector, ComplianceError> {
    match values.first().and_then(|value| value.kind.as_ref()) {
        Some(proto::value::Kind::CardType(_)) => {
            permanent_type_operands(values).map(PermanentSelector::CardTypes)
        }
        Some(proto::value::Kind::Subtype(_)) => {
            basic_land::operands(values).map(PermanentSelector::BasicLandTypes)
        }
        _ => Err(ComplianceError::invalid(
            "local destroy-all operands must share one typed selector domain",
        )),
    }
}

fn subtype_operand(value: &proto::Value) -> Result<String, ComplianceError> {
    let Some(proto::value::Kind::Subtype(value)) = value.kind.as_ref() else {
        return Err(ComplianceError::invalid(
            "local static subtype selector must be a subtype",
        ));
    };
    if value.is_empty() {
        return Err(ComplianceError::invalid(
            "local static subtype selector cannot be empty",
        ));
    }
    match value.as_str() {
        "goblin" => Ok("Goblin".to_owned()),
        "merfolk" => Ok("Merfolk".to_owned()),
        _ => Err(ComplianceError::unsupported(
            "local static subtype is outside the implemented portable vocabulary",
        )),
    }
}

pub(super) fn target_subtype_operand(value: &proto::Value) -> Result<String, ComplianceError> {
    let Some(proto::value::Kind::Subtype(value)) = value.kind.as_ref() else {
        return Err(ComplianceError::invalid(
            "local target subtype selector must be a subtype",
        ));
    };
    match value.as_str() {
        "wall" => Ok("Wall".to_owned()),
        "forest" => Ok("Forest".to_owned()),
        "island" => Ok("Island".to_owned()),
        "mountain" => Ok("Mountain".to_owned()),
        "swamp" => Ok("Swamp".to_owned()),
        "golem" => Ok("Golem".to_owned()),
        "assembly_worker" => Ok("Assembly-Worker".to_owned()),
        _ => Err(ComplianceError::unsupported(
            "local target subtype is outside the implemented portable vocabulary",
        )),
    }
}

fn granted_keyword_operand(
    value: &proto::Value,
) -> Result<vizier_content_magic::GrantedKeyword, ComplianceError> {
    let Some(proto::value::Kind::Keyword(value)) = value.kind.as_ref() else {
        return Err(ComplianceError::invalid(
            "local static granted ability must be a keyword",
        ));
    };
    match value.as_str() {
        "fear" => Ok(vizier_content_magic::GrantedKeyword::Fear),
        "banding" => Ok(vizier_content_magic::GrantedKeyword::Banding),
        "bands_with_other" => Ok(vizier_content_magic::GrantedKeyword::BandsWithOther),
        "bands_with_other_legendary" => {
            Ok(vizier_content_magic::GrantedKeyword::BandsWithOtherLegendary)
        }
        "defender" => Ok(vizier_content_magic::GrantedKeyword::Defender),
        "deathtouch" => Ok(vizier_content_magic::GrantedKeyword::Deathtouch),
        "flying" => Ok(vizier_content_magic::GrantedKeyword::Flying),
        "horsemanship" => Ok(vizier_content_magic::GrantedKeyword::Horsemanship),
        "haste" => Ok(vizier_content_magic::GrantedKeyword::Haste),
        "forestwalk" => Ok(vizier_content_magic::GrantedKeyword::Forestwalk),
        "islandwalk" => Ok(vizier_content_magic::GrantedKeyword::Islandwalk),
        "lifelink" => Ok(vizier_content_magic::GrantedKeyword::Lifelink),
        "mountainwalk" => Ok(vizier_content_magic::GrantedKeyword::Mountainwalk),
        "swampwalk" => Ok(vizier_content_magic::GrantedKeyword::Swampwalk),
        "first_strike" => Ok(vizier_content_magic::GrantedKeyword::FirstStrike),
        "double_strike" => Ok(vizier_content_magic::GrantedKeyword::DoubleStrike),
        "indestructible" => Ok(vizier_content_magic::GrantedKeyword::Indestructible),
        "reach" => Ok(vizier_content_magic::GrantedKeyword::Reach),
        "shadow" => Ok(vizier_content_magic::GrantedKeyword::Shadow),
        "skulk" => Ok(vizier_content_magic::GrantedKeyword::Skulk),
        "infect" => Ok(vizier_content_magic::GrantedKeyword::Infect),
        "intimidate" => Ok(vizier_content_magic::GrantedKeyword::Intimidate),
        "trample" => Ok(vizier_content_magic::GrantedKeyword::Trample),
        "menace" => Ok(vizier_content_magic::GrantedKeyword::Menace),
        "shroud" => Ok(vizier_content_magic::GrantedKeyword::Shroud),
        _ => Err(ComplianceError::unsupported(
            "local static keyword is outside the implemented portable vocabulary",
        )),
    }
}

fn zone_move_destination_operand(
    value: &proto::Value,
) -> Result<ZoneMoveDestination, ComplianceError> {
    let Some(proto::value::Kind::RuleKey(value)) = value.kind.as_ref() else {
        return Err(ComplianceError::invalid(
            "local move destination must be a rule key",
        ));
    };
    match value.as_str() {
        "owner_hand" => Ok(ZoneMoveDestination::OwnerHand),
        "source_controller_battlefield" => Ok(ZoneMoveDestination::SourceControllerBattlefield),
        _ => Err(ComplianceError::unsupported(
            "local move destination is outside the implemented portable vocabulary",
        )),
    }
}

fn color_operand(value: &proto::Value) -> Result<ManaColor, ComplianceError> {
    let Some(proto::value::Kind::Color(value)) = value.kind else {
        return Err(ComplianceError::invalid(
            "local operation operand must be a color",
        ));
    };
    match proto::Color::try_from(value)
        .map_err(|_| ComplianceError::invalid("local operation operand has an unknown color"))?
    {
        proto::Color::White => Ok(ManaColor::White),
        proto::Color::Blue => Ok(ManaColor::Blue),
        proto::Color::Black => Ok(ManaColor::Black),
        proto::Color::Red => Ok(ManaColor::Red),
        proto::Color::Green => Ok(ManaColor::Green),
        proto::Color::Unspecified => Err(ComplianceError::invalid(
            "local operation color cannot be unspecified",
        )),
    }
}

fn mana_kind_operand(value: &proto::Value) -> Result<ManaColor, ComplianceError> {
    let Some(proto::value::Kind::ManaKind(value)) = value.kind else {
        return Err(ComplianceError::invalid(
            "local mana operation kind must be a mana kind",
        ));
    };
    match proto::ManaKind::try_from(value)
        .map_err(|_| ComplianceError::invalid("local mana operation has an unknown mana kind"))?
    {
        proto::ManaKind::White => Ok(ManaColor::White),
        proto::ManaKind::Blue => Ok(ManaColor::Blue),
        proto::ManaKind::Black => Ok(ManaColor::Black),
        proto::ManaKind::Red => Ok(ManaColor::Red),
        proto::ManaKind::Green => Ok(ManaColor::Green),
        proto::ManaKind::Colorless => Ok(ManaColor::Colorless),
        proto::ManaKind::Unspecified
        | proto::ManaKind::Generic
        | proto::ManaKind::Snow
        | proto::ManaKind::Variable => Err(ComplianceError::unsupported(
            "mana production kind is not a producible mana kind",
        )),
    }
}

fn content_mana_kind_operand(value: &proto::Value) -> Result<ContentManaKind, ComplianceError> {
    let Some(proto::value::Kind::ManaKind(value)) = value.kind else {
        return Err(ComplianceError::invalid(
            "local mana spend-as operand must be a mana kind",
        ));
    };
    match proto::ManaKind::try_from(value).map_err(|_| {
        ComplianceError::invalid("local mana spend-as operand has an unknown mana kind")
    })? {
        proto::ManaKind::White => Ok(ContentManaKind::White),
        proto::ManaKind::Blue => Ok(ContentManaKind::Blue),
        proto::ManaKind::Black => Ok(ContentManaKind::Black),
        proto::ManaKind::Red => Ok(ContentManaKind::Red),
        proto::ManaKind::Green => Ok(ContentManaKind::Green),
        proto::ManaKind::Colorless => Ok(ContentManaKind::Colorless),
        proto::ManaKind::Unspecified
        | proto::ManaKind::Generic
        | proto::ManaKind::Snow
        | proto::ManaKind::Variable => Err(ComplianceError::unsupported(
            "mana spend-as kind must be a producible mana kind",
        )),
    }
}

fn type_line(card: &proto::CardDefinition) -> String {
    let mut left = card
        .supertypes
        .iter()
        .chain(&card.card_types)
        .map(|value| title_case(value))
        .collect::<Vec<_>>()
        .join(" ");
    if !card.subtypes.is_empty() {
        left.push_str(" — ");
        left.push_str(
            &card
                .subtypes
                .iter()
                .map(|value| title_case(value))
                .collect::<Vec<_>>()
                .join(" "),
        );
    }
    left
}

fn mana_cost(cost: &proto::ManaCost) -> Result<String, ComplianceError> {
    let mut output = String::new();
    for requirement in &cost.requirements {
        let kind = requirement.kind();
        if requirement.amount < 0 {
            return Err(ComplianceError::invalid(
                "local card mana requirements must be nonnegative",
            ));
        }
        match kind {
            proto::ManaKind::Generic => {
                write!(output, "{{{}}}", requirement.amount)
                    .expect("writing a mana cost to String cannot fail");
            }
            proto::ManaKind::White
            | proto::ManaKind::Blue
            | proto::ManaKind::Black
            | proto::ManaKind::Red
            | proto::ManaKind::Green
            | proto::ManaKind::Colorless
            | proto::ManaKind::Snow => {
                let symbol = mana_symbol(kind);
                for _ in 0..requirement.amount {
                    output.push('{');
                    output.push_str(symbol);
                    output.push('}');
                }
            }
            proto::ManaKind::Variable if requirement.amount == 1 => output.push_str("{X}"),
            proto::ManaKind::Variable => {
                return Err(ComplianceError::invalid(
                    "variable mana cost requires exactly one symbol",
                ));
            }
            proto::ManaKind::Unspecified => {
                return Err(ComplianceError::invalid(
                    "local card mana requirement has no kind",
                ));
            }
        }
    }
    Ok(output)
}

#[cfg(test)]
#[path = "content_life_paid_mana_tests.rs"]
mod life_paid_mana_tests;

#[cfg(test)]
#[path = "content_combat_modification_tests.rs"]
mod combat_modification_tests;

#[cfg(test)]
#[path = "content_exalted_tests.rs"]
mod exalted_tests;

#[cfg(test)]
#[path = "content_prowess_tests.rs"]
mod prowess_tests;

#[cfg(test)]
#[path = "content_rampage_tests.rs"]
mod rampage_tests;

#[cfg(test)]
#[path = "content_schedule_tests.rs"]
mod schedule_tests;

#[cfg(test)]
#[path = "content_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "content_turned_permanent_tests.rs"]
mod turned_permanent_tests;

#[cfg(test)]
#[path = "content_variant_layout_tests.rs"]
mod variant_layout_tests;

fn red_target_spell_copy() -> AbilityAst {
    targeted_spell(
        TargetSpecPredicate::SpellCardTypes(vec!["Instant".to_owned(), "Sorcery".to_owned()]),
        vec![EffectSpec::CopyTargetSpell(
            vizier_content_magic::SpellCopySpec::Target {
                replacement_colors: Some(vec![vizier_content_magic::ManaColor::Red]),
            },
        )],
    )
}
