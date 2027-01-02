#[path = "catalog_builder_extension.rs"]
pub(crate) mod extension;
#[path = "catalog_mana_spend_restrictions.rs"]
mod mana_spend_restrictions;
#[path = "catalog_builder_static.rs"]
mod static_builder;
use static_builder::static_contributions;
#[path = "catalog_builder_self_reference.rs"]
mod self_reference;
use self_reference::card_name_self_reference_trait;

use super::{
    AbilityDefId, AbilityDefinition, AbilityKind, AbilityLinkRole, AbilityPrograms, AbilityTrait,
    ActivationDefinition, AdditionalCostDefinition, CardDefId, CardDefinition, CatalogAssembler,
    CatalogError, ColorSet, CompiledAbility, CompiledCard, ComponentDefId, ComponentDefinition,
    CostExprId, DefinitionCatalog, FaceDefId, FaceDefinition, ManaColor, ManaCostExpr, ManaKind,
    ManaSymbol, ModeChoiceDefinition, ModeDefinition, NumberExpr, PermanentType,
    PrintingDefinition, PrintingId, ProgramId, ResolutionNumberExpression,
    ResolutionObjectChoiceDefinition, ResolutionObjectDefinition, ResolutionPaymentCost,
    ResolutionPaymentDefinition, ResolutionSacrificeDefinition, SemanticRegistries,
    SemanticRegistry, StaticContribution, StaticPermanentSelector, StaticSelectorDefinition,
    TargetCharacteristic, TargetCharacteristicComparison, TargetComparison,
    TargetControllerRelation, TargetCountCostIncreaseDefinition, TargetGroupDefinition,
    TargetOwnerRelation, TargetPredicate, TokenDefId, TokenDefinition, TriggerConditionDefinition,
    TriggerDefinition, TypeLine, ZonePredicate,
};
use crate::IdLedger;
use crate::token_key::TokenKey;
use crate::{
    AbilityOwner, AbilitySpec, CompiledToken, EffectSpec, TargetSpecPredicate, TextWordDomain,
    TriggerConditionSpec,
};
use std::collections::{BTreeMap, BTreeSet};
use vizier_content_magic::RowIds;
use vizier_core::DenseId;
use vizier_rules::{Program, ProgramKind, Ruleset, SemanticNamespace};
#[path = "catalog_builder_mode_continuous.rs"]
mod mode_continuous;
#[path = "catalog_builder_named_tokens.rs"]
mod named_tokens;
#[path = "catalog_builder_numbers.rs"]
mod numbers;
use numbers::{parse_loyalty, parse_number};
#[path = "catalog_builder_optional_resolution.rs"]
mod optional_resolution;
use optional_resolution::has_optional_resolution;
#[path = "catalog_builder_programs.rs"]
mod programs;
use programs::{
    push_mode_programs, push_optional_program, push_resolution_payment_cost,
    resolution_object_definitions,
};
#[path = "catalog_builder_target_values.rs"]
mod target_values;
#[path = "catalog_builder_targets.rs"]
mod targets;
#[path = "catalog_builder_trigger_captures.rs"]
mod trigger_captures;
use targets::{
    card_type_ids, target_groups, target_predicate, target_predicate_reading,
    targeted_permanent_type_ids,
};
#[path = "catalog_builder_entwine.rs"]
mod entwine;

#[path = "catalog_builder_additional_cost.rs"]
mod additional_cost;
#[path = "catalog_builder_transform_faces.rs"]
mod transform_faces;
#[path = "catalog_builder_trigger_observation.rs"]
mod trigger_observation;
use additional_cost::additional_cost_definitions;
#[path = "catalog_builder_buyback.rs"]
mod buyback;
#[path = "catalog_builder_converted_cast.rs"]
mod converted_cast;
#[path = "catalog_builder_costs.rs"]
mod costs;
#[path = "catalog_builder_display.rs"]
pub(crate) mod display;
#[path = "catalog_builder_evoke.rs"]
mod evoke;
#[path = "catalog_builder_splice.rs"]
mod splice;
#[path = "catalog_builder_suspend.rs"]
mod suspend;
pub(crate) use additional_cost::lower_costs as lower_additional_costs;
pub(crate) use costs::{parse_mana_cost, parse_mana_symbol};
#[path = "catalog_builder_colors.rs"]
mod colors;
pub(crate) use colors::colors_from_cost;
use colors::insert_kind;
#[cfg(test)]
#[path = "catalog_builder_hybrid_tests.rs"]
pub(crate) mod hybrid_tests;

/// # Errors
/// Returns [`CatalogError`] for incomplete or noncanonical catalog inputs.
pub fn build_catalog(
    cards: Vec<CompiledCard>,
    ruleset: &Ruleset,
) -> Result<DefinitionCatalog, CatalogError> {
    assemble(cards, ruleset, false, None).map(|(catalog, _)| catalog)
}
pub(crate) fn build_catalog_with_syntax(
    cards: Vec<CompiledCard>,
    ruleset: &Ruleset,
) -> Result<(DefinitionCatalog, Vec<crate::AbilityBinding>), CatalogError> {
    assemble(cards, ruleset, true, None)
}
/// Links a release: each row and name keeps the ID that the ledger holds, and
/// the ledger takes the IDs of the new ones.
pub(crate) fn build_release_catalog(
    cards: Vec<CompiledCard>,
    ruleset: &Ruleset,
    ledger: &mut IdLedger,
) -> Result<(DefinitionCatalog, Vec<crate::AbilityBinding>), CatalogError> {
    assemble(cards, ruleset, true, Some(ledger))
}
fn assemble(
    mut cards: Vec<CompiledCard>,
    ruleset: &Ruleset,
    retain_syntax: bool,
    ledger: Option<&mut IdLedger>,
) -> Result<(DefinitionCatalog, Vec<crate::AbilityBinding>), CatalogError> {
    cards.sort_by(|left, right| {
        crate::card_identity(&left.card.oracle_id, left.card.local_id.as_ref()).cmp(
            &crate::card_identity(&right.card.oracle_id, right.card.local_id.as_ref()),
        )
    });
    validate_oracle_ids(&cards)?;
    for card in &cards {
        crate::compiler_meld::validate_abilities(card)?;
    }
    let Some(ledger) = ledger else {
        let registries = collect_registries(&cards, ruleset, None)?;
        return CatalogBuilder::new(registries, retain_syntax).build(cards);
    };
    let kept = ledger.registries()?;
    let registries = collect_registries(&cards, ruleset, kept.as_ref())?;
    let assembler = CatalogAssembler::with_row_ids(registries, ledger.rows().clone());
    let (catalog, syntax, rows) =
        CatalogBuilder::with_catalog(assembler, retain_syntax).build_with_row_ids(cards)?;
    *ledger = IdLedger::of(&catalog.registries, rows);
    Ok((catalog, syntax))
}
pub(super) struct CatalogBuilder {
    catalog: CatalogAssembler,
    syntax: Option<Vec<crate::AbilityBinding>>,
    token_ids: BTreeMap<TokenKey, TokenDefId>,
    emblems: BTreeMap<crate::LocalCardId, CardDefId>,
    emblem_bindings: BTreeMap<(FaceDefId, u32), CardDefId>,
    conjure_definitions: BTreeMap<String, CardDefId>,
    /// Cards that the catalog already holds and that new cards name.
    named_sources: Vec<CompiledCard>,
    deferred_continuous_programs: Vec<(ProgramId, Program)>,
    deferred_condition_programs: Vec<(ProgramId, Program)>,
    /// Each with its owner, source name and the ledger owner of its rows.
    deferred_linked_abilities: Vec<(CompiledAbility, AbilityOwner, String, String)>,
    continuous_program_start: usize,
    condition_program_start: usize,
}
/// A token's printed number, or the X that its creating instruction gives.
fn token_stat(printed: i64, at_creation: bool) -> NumberExpr {
    if at_creation {
        NumberExpr::Variable(vizier_content_magic::NumberVariable::ChosenX)
    } else {
        NumberExpr::Constant(printed)
    }
}
fn defines_own_characteristics(ability: &CompiledAbility) -> bool {
    ability.spec.active_zones == [crate::AbilityZone::Any]
        && ability.program.operations.iter().any(|operation| {
            matches!(
                operation,
                vizier_rules::Operation::EmitContribution {
                    kind: vizier_rules::ContributionKind::DefinePowerToughness
                        | vizier_rules::ContributionKind::DefinePowerToughnessByValue
                        | vizier_rules::ContributionKind::DefineCharacteristics
                        // "All colors" sets the colors of its own source.
                        | vizier_rules::ContributionKind::SetColorSet,
                    ..
                }
            )
        })
}

impl CatalogBuilder {
    pub(super) fn new(registries: SemanticRegistries, retain_syntax: bool) -> Self {
        Self::with_catalog(CatalogAssembler::new(registries), retain_syntax)
    }

    pub(super) fn with_catalog(catalog: CatalogAssembler, retain_syntax: bool) -> Self {
        Self {
            catalog,
            syntax: retain_syntax.then(Vec::new),
            token_ids: BTreeMap::new(),
            emblems: BTreeMap::new(),
            emblem_bindings: BTreeMap::new(),
            conjure_definitions: BTreeMap::new(),
            named_sources: Vec::new(),
            deferred_continuous_programs: Vec::new(),
            deferred_condition_programs: Vec::new(),
            deferred_linked_abilities: Vec::new(),
            continuous_program_start: 0,
            condition_program_start: 0,
        }
    }
    pub(super) fn build(
        self,
        cards: Vec<CompiledCard>,
    ) -> Result<(DefinitionCatalog, Vec<crate::AbilityBinding>), CatalogError> {
        self.build_with_row_ids(cards)
            .map(|(catalog, syntax, _)| (catalog, syntax))
    }

    fn build_with_row_ids(
        mut self,
        cards: Vec<CompiledCard>,
    ) -> Result<(DefinitionCatalog, Vec<crate::AbilityBinding>, RowIds), CatalogError> {
        let mut tokens = collect_tokens(&cards)?;
        let sources = std::mem::take(&mut self.named_sources);
        let named = named_tokens::find(cards.iter().chain(&sources), &tokens)?;
        named_tokens::bind(&mut tokens, &named);
        let abilities = cards
            .iter()
            .flat_map(|card| &card.abilities)
            .chain(tokens.values().flat_map(|token| &token.abilities));
        self.continuous_program_start =
            self.catalog.program_count() + base_program_count(abilities.clone());
        let linked_continuous_start =
            self.catalog.program_count() + program_count_without_conditions(abilities.clone());
        self.condition_program_start = linked_continuous_start
            + abilities
                .filter(|ability| is_linked_companion(ability))
                .map(continuous_program_count)
                .sum::<usize>();
        for (offset, compiled) in cards.iter().enumerate() {
            if compiled.card.layout == crate::Layout::Emblem
                && let Some(local) = &compiled.card.local_id
                && self
                    .emblems
                    .insert(
                        local.clone(),
                        self.catalog.card_id(&card_owner(&compiled.card), offset)?,
                    )
                    .is_some()
            {
                return Err(CatalogError::InvalidReference);
            }
        }
        self.index_conjure_definitions(&cards)?;
        self.add_tokens(&tokens, &named)?;
        for card in cards {
            self.add_card(card)?;
        }
        if self.catalog.program_count() != self.continuous_program_start {
            return Err(CatalogError::InvalidReference);
        }
        for (id, program) in std::mem::take(&mut self.deferred_continuous_programs) {
            self.catalog.push_reserved_program(id, program);
        }
        // Linked abilities are emitted after the ordinary contributions. Their
        // own contributions follow all linked primary programs, so neither
        // range overlaps a primary or a deferred condition.
        self.continuous_program_start = linked_continuous_start;
        let deferred_linked_abilities = std::mem::take(&mut self.deferred_linked_abilities);
        for (ability, owner, source_name, row_owner) in deferred_linked_abilities {
            self.catalog.begin_owner(&row_owner);
            self.add_abilities(std::iter::once(&ability), owner, &source_name, false)?;
        }
        if self.catalog.program_count() != linked_continuous_start {
            return Err(CatalogError::InvalidReference);
        }
        for (id, program) in std::mem::take(&mut self.deferred_continuous_programs) {
            self.catalog.push_reserved_program(id, program);
        }
        if self.catalog.program_count() != self.condition_program_start {
            return Err(CatalogError::InvalidReference);
        }
        for (id, program) in std::mem::take(&mut self.deferred_condition_programs) {
            self.catalog.push_reserved_program(id, program);
        }
        crate::compiler_initiative::link_rules(&mut self.catalog)?;
        let (catalog, rows) = self.catalog.finish_with_row_ids()?;
        let syntax =
            crate::catalog_ability_syntax::bind(self.syntax.unwrap_or_default(), &catalog)?;
        Ok((catalog, syntax, rows))
    }
    fn index_conjure_definitions(&mut self, cards: &[CompiledCard]) -> Result<(), CatalogError> {
        let pending = cards
            .iter()
            .flat_map(CompiledCard::all_abilities)
            .flat_map(|ability| &ability.named_conjure)
            .map(String::as_str)
            .collect::<std::collections::BTreeSet<_>>();
        if pending.is_empty() {
            return Ok(());
        }
        for (offset, card) in cards.iter().enumerate() {
            let name = &card.card.name;
            if pending.contains(name.as_str())
                && card.card.layout == crate::Layout::Normal
                && card.card.local_id.is_none()
                && self
                    .conjure_definitions
                    .insert(
                        name.clone(),
                        self.catalog.card_id(&card_owner(&card.card), offset)?,
                    )
                    .is_some()
            {
                return Err(CatalogError::InvalidReference);
            }
        }
        for name in pending {
            if let Some(existing) = self.catalog.existing_card_by_name(name)
                && self
                    .conjure_definitions
                    .insert(name.to_owned(), existing)
                    .is_some()
            {
                return Err(CatalogError::InvalidReference);
            }
        }
        Ok(())
    }

    fn add_card(&mut self, compiled: CompiledCard) -> Result<(), CatalogError> {
        let owner = card_owner(&compiled.card);
        self.catalog.begin_owner(&owner);
        let card_id: CardDefId = self.catalog.card_id(&owner, 0)?;
        let mut faces = Vec::with_capacity(compiled.card.faces.len());
        for face_index in 0..compiled.card.faces.len() {
            faces.push(self.add_face(&compiled, card_id, face_index)?);
        }
        let default_face = *faces.first().ok_or(CatalogError::MissingFace)?;
        let color_identity = self.card_color_identity(&compiled, &faces)?;
        let keywords = compiled
            .card
            .keywords
            .iter()
            .filter(|keyword| {
                !keyword.eq_ignore_ascii_case("Transform")
                    && !keyword.eq_ignore_ascii_case("Meld")
                    && !keyword.eq_ignore_ascii_case("Convert")
            })
            .map(|keyword| registry_id(&self.catalog.registries().keywords, keyword))
            .collect::<Result<Vec<_>, _>>()?;
        let components = self.add_components(card_id, &compiled.card.components)?;
        let printing: PrintingId = self.catalog.next_printing_id()?;
        self.catalog.push_printing(PrintingDefinition {
            id: printing,
            card: card_id,
            source_schema_version: compiled.card.printing.source_schema_version,
            printing_id: compiled.card.printing.printing_id.clone(),
            set_code: compiled.card.printing.set_code.clone(),
            collector_number: compiled.card.printing.collector_number.clone(),
            games: compiled.card.printing.games.clone(),
            source_uri: compiled.card.printing.source_uri.clone(),
        });
        let mut deck_restrictions = compiled.card.deck_restrictions;
        if let Some(partner) = &compiled.card.partner_with {
            let partner = registry_id(&self.catalog.registries().card_names, partner)?;
            deck_restrictions.insert(vizier_content_magic::CardDeckRestriction::Partner(
                vizier_content_magic::PartnerAbility::With(partner),
            ));
        }
        self.catalog.push_card(CardDefinition {
            id: card_id,
            oracle_id: compiled.card.oracle_id,
            local_id: compiled.card.local_id,
            original_set_codes: compiled.card.original_set_codes,
            name: registry_id(&self.catalog.registries().card_names, &compiled.card.name)?,
            layout: compiled.card.layout,
            faces,
            default_face,
            color_identity,
            color_identity_is_explicit: compiled.card.color_identity.is_some(),
            produced_mana: compiled
                .card
                .produced_mana
                .as_deref()
                .map(parse_mana_kinds)
                .transpose()?,
            components,
            printing,
            keywords,
            deck_restrictions,
            casting_restrictions: compiled.card.casting_restrictions,
        });
        Ok(())
    }
    fn add_face(
        &mut self,
        compiled: &CompiledCard,
        card_id: CardDefId,
        face_index: usize,
    ) -> Result<FaceDefId, CatalogError> {
        let face = &compiled.card.faces[face_index];
        let face_id: FaceDefId = self.catalog.next_face_id()?;
        let cost_id: CostExprId = self.catalog.next_cost_id()?;
        let mana_cost = parse_mana_cost(&face.mana_symbols)?;
        let colors = face
            .colors
            .as_deref()
            .map(parse_colors)
            .transpose()?
            .unwrap_or_else(|| colors_from_cost(&mana_cost));
        self.catalog.push_cost(mana_cost);
        let kicker_cost = compiled.kicker_costs[face_index]
            .as_ref()
            .map(|cost| {
                let id: CostExprId = self.catalog.next_cost_id()?;
                self.catalog.push_cost(cost.mana_cost.clone());
                let second = cost
                    .second
                    .as_ref()
                    .map(|second| {
                        let id: CostExprId = self.catalog.next_cost_id()?;
                        self.catalog.push_cost(second.clone());
                        Ok(id)
                    })
                    .transpose()?;
                Ok(crate::KickerCost {
                    mana_cost: id,
                    repeatable: cost.repeatable,
                    second,
                })
            })
            .transpose()?;
        let kicker_additional_costs =
            additional_cost::lower_costs(&face.kicker_additional_costs, self.catalog.registries())?;
        let bestow_cost = costs::add_typed_mana_cost(&mut self.catalog, face.bestow_cost.as_ref())?;
        let buyback = buyback::add(&mut self.catalog, face.buyback.as_ref())?;
        let sneak_cost = costs::add_typed_mana_cost(&mut self.catalog, face.sneak_cost.as_ref())?;
        let (evoke_cost, evoke_additional_costs) = evoke::add(&mut self.catalog, face)?;
        let escape = costs::add_escape(&mut self.catalog, face.escape.as_ref())?;
        let (converted_cast_cost, converted_cast_ordinal) =
            converted_cast::add(&mut self.catalog, compiled, face_index)?;
        let disturb_cost =
            costs::add_typed_mana_cost(&mut self.catalog, face.disturb_cost.as_ref())?;
        let harmonize_cost =
            costs::add_typed_mana_cost(&mut self.catalog, face.harmonize_cost.as_ref())?;
        let flashback_cost =
            costs::add_typed_mana_cost(&mut self.catalog, face.flashback_cost.as_ref())?;
        let flashback_additional_costs = additional_cost::lower_costs(
            &face.flashback_additional_costs,
            self.catalog.registries(),
        )?;
        let freerunning_additional_costs = additional_cost::lower_costs(
            &face.freerunning_additional_costs,
            self.catalog.registries(),
        )?;
        let freerunning_cost =
            costs::add_typed_mana_cost(&mut self.catalog, face.freerunning_cost.as_ref())?;
        let prowl_cost = costs::add_typed_mana_cost(&mut self.catalog, face.prowl_cost.as_ref())?;
        let spectacle_cost =
            costs::add_typed_mana_cost(&mut self.catalog, face.spectacle_cost.as_ref())?;
        let mayhem = face
            .mayhem
            .as_ref()
            .map(|spec| {
                costs::add_typed_mana_cost(&mut self.catalog, spec.mana_cost.as_ref())
                    .map(|cost| vizier_content_magic::MayhemDefinition { cost })
            })
            .transpose()?;
        let madness_cost =
            costs::add_typed_mana_cost(&mut self.catalog, face.madness_cost.as_ref())?;
        let miracle_cost =
            costs::add_typed_mana_cost(&mut self.catalog, face.miracle_cost.as_ref())?;
        let mutate = face
            .mutate
            .as_ref()
            .map(|spec| {
                let cost = costs::add_typed_mana_cost(&mut self.catalog, Some(&spec.mana_cost))?
                    .ok_or(CatalogError::InvalidReference)?;
                Ok(vizier_content_magic::MutateDefinition {
                    cost,
                    from_graveyard: spec.from_graveyard,
                })
            })
            .transpose()?;
        let splice = splice::add(&mut self.catalog, &face.splice)?;
        let suspend = suspend::add(&mut self.catalog, face.suspend.as_ref())?;
        for ability in compiled.abilities.iter().filter(|ability| {
            usize::try_from(ability.face_index) == Ok(face_index)
                && (compiled
                    .emblems
                    .contains_key(&(ability.face_index, ability.ordinal))
                    || crate::compiler_emblem::abilities(&ability.spec).is_some())
        }) {
            let identity = crate::compiler_emblem::template_identity(
                &compiled.card,
                ability.face_index,
                ability.ordinal,
            )
            .ok_or(CatalogError::InvalidReference)?;
            let definition = *self
                .emblems
                .get(&identity)
                .ok_or(CatalogError::InvalidReference)?;
            if self
                .emblem_bindings
                .insert((face_id, ability.ordinal), definition)
                .is_some()
            {
                return Err(CatalogError::InvalidReference);
            }
        }
        let ability_ids = self.add_abilities(
            compiled
                .abilities
                .iter()
                .filter(|ability| usize::try_from(ability.face_index) == Ok(face_index)),
            AbilityOwner::Face(face_id),
            &face.name,
            true,
        )?;
        let keywords = transform_faces::keywords(compiled, face_index);
        let keyword_ordinals =
            crate::compiler_source_keyword_order::ordinals(compiled, face_index, &keywords);
        if let Some(dungeon) = &compiled.card.dungeon {
            crate::compiler_dungeon::link(&mut self.catalog, card_id, dungeon, &ability_ids)?;
        }
        self.catalog.push_face(FaceDefinition {
            id: face_id,
            card: card_id,
            oracle_id: face.oracle_id.clone(),
            name: registry_id(&self.catalog.registries().card_names, &face.name)?,
            mana_cost: cost_id,
            kicker_cost,
            kicker_additional_costs,
            gift: face.gift,
            bestow_cost,
            buyback,
            evoke_additional_costs,
            evoke_cost,
            sneak_cost,
            disturb_cost,
            converted_cast_cost,
            converted_cast_ordinal,
            flashback_cost,
            flashback_additional_costs,
            harmonize_cost,
            mayhem,
            freerunning_cost,
            freerunning_additional_costs,
            prowl_cost,
            spectacle_cost,
            freerunning_ordinal: crate::compiler_freerunning::ordinal(compiled, face_index),
            prowl_ordinal: crate::compiler_prowl::ordinal(compiled, face_index),
            spectacle_ordinal: crate::compiler_spectacle::ordinal(compiled, face_index),
            escape,
            suspend,
            madness_cost,
            miracle_cost,
            graveyard_discard_permission: face.graveyard_discard_permission,
            mutate,
            splice,
            colors,
            colors_are_explicit: face.colors.is_some(),
            color_indicator: face
                .color_indicator
                .as_deref()
                .map(parse_colors)
                .transpose()?,
            produced_mana: face_produced_mana(face)?,
            type_line: registered_type_line(self.catalog.registries(), &face.type_line)?,
            power: parse_number(face.power.as_deref())?,
            toughness: parse_number(face.toughness.as_deref())?,
            loyalty: parse_loyalty(face.loyalty.as_deref())?,
            defense: parse_number(face.defense.as_deref())?,
            abilities: ability_ids,
            keywords: keywords
                .iter()
                .map(|keyword| registry_id(&self.catalog.registries().keywords, keyword))
                .collect::<Result<Vec<_>, _>>()?,
            keyword_ordinals,
        });
        Ok(face_id)
    }
    fn card_color_identity(
        &self,
        compiled: &CompiledCard,
        faces: &[FaceDefId],
    ) -> Result<ColorSet, CatalogError> {
        let explicit_color_identity = compiled.card.color_identity.as_deref().map(parse_colors);
        let color_identity = explicit_color_identity.transpose()?.unwrap_or_else(|| {
            compiled.card.faces.iter().zip(faces).enumerate().fold(
                ColorSet::default(),
                |mut result, (index, (source, face))| {
                    if let Some(definition) = self.catalog.face(*face) {
                        let colors = if compiled.face_declares_devoid(index) {
                            colors_from_cost(
                                &parse_mana_cost(&source.mana_symbols)
                                    .expect("face mana cost was parsed above"),
                            )
                        } else {
                            definition.colors
                        };
                        for color in [
                            ManaColor::White,
                            ManaColor::Blue,
                            ManaColor::Black,
                            ManaColor::Red,
                            ManaColor::Green,
                        ] {
                            if colors.contains(color) {
                                result.insert(color);
                            }
                        }
                    }
                    result
                },
            )
        });
        Ok(color_identity)
    }

    /// The row of a condition, whose program follows every other one.
    fn defer_condition_program(&mut self, condition: Program) -> Result<ProgramId, CatalogError> {
        let id = self.catalog.reserve_program_id(
            self.condition_program_start + self.deferred_condition_programs.len(),
        )?;
        self.deferred_condition_programs.push((id, condition));
        Ok(id)
    }

    fn register_casting_cost(&mut self, ability: &CompiledAbility) -> Result<(), CatalogError> {
        if let Ok(vizier_content_magic::StaticRestriction::CastingAbility(grant)) =
            vizier_content_magic::decode_static_restriction(&ability.program)
            && let Some(mana) = grant.fixed_cost()
        {
            costs::add_typed_mana_cost(&mut self.catalog, Some(&mana))?
                .ok_or(CatalogError::InvalidReference)?;
        }
        Ok(())
    }

    fn add_abilities<'a>(
        &mut self,
        abilities: impl Iterator<Item = &'a CompiledAbility> + Clone,
        owner: AbilityOwner,
        source_name: &str,
        defer_linked: bool,
    ) -> Result<Vec<AbilityDefId>, CatalogError> {
        if defer_linked {
            let row_owner = self.catalog.owner().to_owned();
            self.deferred_linked_abilities.extend(
                abilities
                    .clone()
                    .filter(|ability| is_linked_companion(ability))
                    .cloned()
                    .map(|ability| (ability, owner, source_name.to_owned(), row_owner.clone())),
            );
        }
        let definitions = abilities
            .filter(|ability| !defer_linked || !is_linked_companion(ability))
            .map(|ability| {
                let bound = crate::compiler_draw_life::registered_ability(
                    ability,
                    self.catalog.registries(),
                )?;
                let ability = bound.as_ref();
                let id: AbilityDefId = self.catalog.next_ability_id()?;
                let program: ProgramId = self.catalog.next_program_id()?;
                self.register_casting_cost(ability)?;
                self.catalog.push_program(ability.program.clone());
                let mode_programs = push_mode_programs(&mut self.catalog, ability, program)?;
                let payment_preparation_program = push_optional_program(
                    &mut self.catalog,
                    ability.payment_preparation_program.as_ref(),
                )?;
                let payment_alternate_program = push_optional_program(
                    &mut self.catalog,
                    ability.payment_alternate_program.as_ref(),
                )?;
                let event_body =
                    push_optional_program(&mut self.catalog, ability.event_body.as_ref())?;
                let condition_program = ability
                    .condition_program
                    .as_ref()
                    .map(|condition| self.defer_condition_program(condition.clone()))
                    .transpose()?;
                let beside_event = crate::compiler_trigger_condition::beside_event(&ability.spec)
                    .map(|condition| self.defer_condition_program(condition))
                    .transpose()?;
                let activation_cost = ability
                    .spec
                    .activation
                    .as_ref()
                    .and_then(|activation| activation.mana_cost.as_ref())
                    .map(|mana_cost| {
                        let id: CostExprId = self.catalog.next_cost_id()?;
                        self.catalog.push_cost(mana_cost.clone());
                        Ok(id)
                    })
                    .transpose()?;
                let resolution_payment_cost = push_resolution_payment_cost(
                    &mut self.catalog,
                    ability.spec.resolution_payment.as_ref(),
                )?;
                let target_count_cost_increase = ability
                    .spec
                    .target_count_cost_increase
                    .as_ref()
                    .map(|increase| {
                        let id: CostExprId = self.catalog.next_cost_id()?;
                        self.catalog.push_cost(increase.cost.clone());
                        Ok(id)
                    })
                    .transpose()?;
                let continuous_programs = ability
                    .continuous_programs
                    .iter()
                    .map(|continuous| {
                        let id = self.catalog.reserve_program_id(
                            self.continuous_program_start + self.deferred_continuous_programs.len(),
                        )?;
                        self.deferred_continuous_programs
                            .push((id, continuous.clone()));
                        Ok(id)
                    })
                    .collect::<Result<Vec<_>, CatalogError>>()?;
                let target_values = target_values::push(&mut self.catalog, &ability.spec.targets)?;
                let trigger_values = target_values::push_trigger(&mut self.catalog, ability)?;
                let mut shape = ability_shape_from_spec(
                    ability,
                    PrimaryProgramIds {
                        resolution: program,
                        kind: ability.program.kind,
                        condition: condition_program,
                        payment_preparation: payment_preparation_program,
                        payment_alternate: payment_alternate_program,
                    },
                    activation_cost,
                    resolution_payment_cost,
                    target_count_cost_increase,
                    (&continuous_programs, &target_values, &trigger_values),
                    self.catalog.registries(),
                )?;
                shape.programs.event_body = event_body;
                if let (Some(id), Some(trigger)) = (beside_event, shape.trigger.as_mut()) {
                    trigger.intervening_condition = Some(TriggerConditionDefinition::Program(id));
                }
                programs::push_cost_adjustment(&mut self.catalog, ability, &mut shape.activation)?;
                programs::push_stated_x(&mut self.catalog, ability, &mut shape.activation)?;
                if let Some(predicate) = &ability.activation_mana_colors_among {
                    let predicate = target_predicate(self.catalog.registries(), predicate)?;
                    shape
                        .activation
                        .as_mut()
                        .ok_or(CatalogError::InvalidReference)?
                        .mana_colors_among = Some(predicate);
                }
                programs::push_static_value(
                    &mut self.catalog,
                    ability,
                    &mut shape.static_contributions,
                )?;
                crate::compiler::keyword_procedures::register_capture(
                    &mut self.catalog,
                    ability,
                    &mut shape.trigger,
                )?;
                add_printed_traits(ability, source_name, &mut shape.traits);
                shape
                    .programs
                    .continuous
                    .extend(continuous_programs.iter().copied());
                let mode_continuous = self.mode_continuous(ability)?;
                let mode_choice = programs::push_mode_choice(
                    &mut self.catalog,
                    &self.token_ids,
                    ability,
                    &mode_programs,
                    &mode_continuous,
                )?;
                let definition = AbilityDefinition {
                    id,
                    owner,
                    ordinal: ability.ordinal,
                    kind: shape.kind,
                    active_zones: shape.active_zones,
                    activation: shape.activation.map(Box::new),
                    additional_costs: shape.additional_costs,
                    target_count_cost_increase: shape.target_count_cost_increase,
                    variable_mana_requirement: ability.spec.variable_mana_requirement,
                    variable_mana_life_gain_bound:
                        crate::compiler_damage::variable_mana_life_gain_bound(&ability.spec),
                    variable_maximum: ability.spec.variable_maximum,
                    trigger: shape.trigger.map(Box::new),
                    trigger_rule: crate::trigger_rule_spec::rule_of(&ability.spec.effects)
                        .map(|rule| {
                            rule.definition(|name| {
                                registry_id(&self.catalog.registries().subtypes, name)
                            })
                            .map(Box::new)
                        })
                        .transpose()?,
                    resolution_payment: shape.resolution_payment.map(Box::new),
                    resolution_sacrifice: shape.resolution_sacrifice.map(Box::new),
                    resolution_object_choice: shape.resolution_object_choice.map(Box::new),
                    resolution_number_choice: ability.resolution_number_choice.clone().or_else(
                        || crate::compiler_resolution_number::choice(&ability.spec).map(Box::new),
                    ),
                    resolution_objects: shape.resolution_objects,
                    resolution_subgame: ability
                        .resolution_subgame
                        .or_else(|| crate::compiler_subgame::definition(&ability.spec)),
                    resolution_mana_spend_restrictions: shape.resolution_mana_spend_restrictions,
                    static_contributions: shape.static_contributions,
                    targets: shape.targets,
                    mode_choice: mode_choice.map(Box::new),
                    traits: shape.traits,
                    captures: ability.program.captures.clone(),
                    link: ability.link,
                    emblem_definition: match owner {
                        AbilityOwner::Face(face) => {
                            self.emblem_bindings.get(&(face, ability.ordinal)).copied()
                        }
                        AbilityOwner::Token(_) => None,
                    },
                    named_conjure_definitions: ability
                        .named_conjure
                        .iter()
                        .map(|name| {
                            self.conjure_definitions
                                .get(name)
                                .copied()
                                .ok_or(CatalogError::InvalidReference)
                        })
                        .collect::<Result<_, _>>()?,
                    token_definitions: ability
                        .referenced_tokens()
                        .map(|token| {
                            self.token_ids
                                .get(&TokenKey::new(token))
                                .copied()
                                .ok_or(CatalogError::InvalidReference)
                        })
                        .collect::<Result<Vec<_>, _>>()?,
                    mechanic: registry_id(
                        &self.catalog.registries().mechanics,
                        &ability.mechanic_id,
                    )?,
                    programs: shape.programs,
                    display: ability
                        .display
                        .as_ref()
                        .map(|display| {
                            let registries = self.catalog.registries();
                            let name = registry_id(&registries.card_names, source_name)?;
                            display::template(display, name, |subtype| {
                                registries.subtypes.id_for(subtype)
                            })
                            .map(Box::new)
                            .ok_or(CatalogError::InvalidReference)
                        })
                        .transpose()?,
                };
                self.record_ability(
                    ability,
                    definition,
                    PrimaryProgramIds {
                        resolution: program,
                        kind: ability.program.kind,
                        condition: condition_program,
                        payment_preparation: payment_preparation_program,
                        payment_alternate: payment_alternate_program,
                    },
                    &mode_programs,
                    &continuous_programs,
                )?;
                Ok(ability.intrinsic.then_some(id))
            })
            .collect::<Result<Vec<_>, CatalogError>>()?;
        Ok(definitions.into_iter().flatten().collect())
    }
    fn add_tokens(
        &mut self,
        tokens: &BTreeMap<TokenKey, &CompiledToken>,
        named: &BTreeMap<String, named_tokens::Named<'_>>,
    ) -> Result<(), CatalogError> {
        for (index, (key, compiled)) in tokens.iter().enumerate() {
            let id = self
                .catalog
                .token_id(&crate::token_key::ledger_owner(&compiled.spec), index)?;
            self.token_ids.insert(key.clone(), id);
        }
        for compiled in tokens.values() {
            let token = &compiled.spec;
            let owner = crate::token_key::ledger_owner(token);
            self.catalog.begin_owner(&owner);
            let id: TokenDefId = self.catalog.token_id(&owner, 0)?;
            if token.named_card {
                let named = named
                    .get(&token.name)
                    .ok_or(CatalogError::InvalidReference)?;
                self.add_named_token(id, named)?;
                continue;
            }
            let mana_cost: CostExprId = self.catalog.next_cost_id()?;
            self.catalog
                .push_cost(token.mana_cost.clone().unwrap_or_else(|| ManaCostExpr {
                    symbols: Vec::new(),
                }));
            let mut colors = ColorSet::default();
            for color in &token.colors {
                colors.insert(*color);
            }
            let abilities = self.add_abilities(
                compiled.abilities.iter(),
                AbilityOwner::Token(id),
                &token.name,
                true,
            )?;
            let is_creature = token
                .permanent_types
                .contains(&crate::PermanentType::Creature);
            // A Vehicle has power and toughness while it is not a creature
            // (rule 301.7).
            let has_stats = is_creature
                || token.subtypes.iter().any(|subtype| subtype == "Vehicle")
                || token.copy_changes.contains(
                    &vizier_content_magic::token_copy_program::CopyChange::SetPowerToughness,
                );
            self.catalog.push_token(TokenDefinition {
                transform_into: token
                    .transform_into
                    .as_deref()
                    .map(|back| self.token_ids[&TokenKey::new(back)]),
                id,
                name: registry_id(&self.catalog.registries().card_names, &token.name)?,
                mana_cost,
                colors,
                printed_colors: token.colors.clone(),
                type_line: TypeLine {
                    supertypes: token
                        .supertypes
                        .iter()
                        .map(|value| registry_id(&self.catalog.registries().supertypes, value))
                        .collect::<Result<_, _>>()?,
                    card_types: token
                        .permanent_types
                        .iter()
                        .map(|value| {
                            registry_id(&self.catalog.registries().card_types, value.oracle_name())
                        })
                        .collect::<Result<_, _>>()?,
                    subtypes: token
                        .subtypes
                        .iter()
                        .map(|value| registry_id(&self.catalog.registries().subtypes, value))
                        .collect::<Result<_, _>>()?,
                },
                power: has_stats.then(|| token_stat(token.power, token.size_at_creation[0])),
                toughness: has_stats
                    .then(|| token_stat(token.toughness, token.size_at_creation[1])),
                loyalty: token
                    .loyalty
                    .map(vizier_content_magic::NumberExpr::Constant),
                abilities,
                keywords: token
                    .keywords
                    .iter()
                    .map(|value| {
                        registry_id(&self.catalog.registries().keywords, value.oracle_name())
                    })
                    .collect::<Result<Vec<_>, _>>()?,
                abilities_as_sentence: token.abilities_as_sentence,
                self_reference_is_creature: token.self_reference_is_creature,
                copy_changes: token.copy_changes.clone(),
            });
        }
        Ok(())
    }

    fn add_components(
        &mut self,
        card: CardDefId,
        components: &[crate::ComponentRelation],
    ) -> Result<Vec<ComponentDefId>, CatalogError> {
        components
            .iter()
            .map(|component| {
                let id: ComponentDefId = self.catalog.next_component_id()?;
                self.catalog.push_component(ComponentDefinition {
                    id,
                    card,
                    external_id: component.external_id.clone(),
                    kind: component.kind,
                    name: registry_id(&self.catalog.registries().card_names, &component.name)?,
                    type_line: component.type_line.clone(),
                    source_uri: component.source_uri.clone(),
                });
                Ok(id)
            })
            .collect()
    }
}

fn base_program_count<'a>(abilities: impl Iterator<Item = &'a CompiledAbility>) -> usize {
    abilities
        .filter(|ability| !is_linked_companion(ability))
        .map(ability_program_count)
        .sum()
}

fn program_count_without_conditions<'a>(
    abilities: impl Iterator<Item = &'a CompiledAbility> + Clone,
) -> usize {
    base_program_count(abilities.clone())
        + abilities
            .clone()
            .filter(|ability| !is_linked_companion(ability))
            .map(continuous_program_count)
            .sum::<usize>()
        + abilities
            .filter(|ability| is_linked_companion(ability))
            .map(ability_program_count)
            .sum::<usize>()
}

fn continuous_program_count(ability: &CompiledAbility) -> usize {
    ability.continuous_programs.len()
        + ability
            .modes
            .iter()
            .map(|mode| mode.continuous_programs.len())
            .sum::<usize>()
}

fn collect_tokens(
    cards: &[CompiledCard],
) -> Result<BTreeMap<TokenKey, &CompiledToken>, CatalogError> {
    let mut tokens: BTreeMap<TokenKey, &CompiledToken> = BTreeMap::new();
    for token in cards.iter().flat_map(|card| &card.tokens) {
        let key = TokenKey::new(&token.spec);
        if tokens
            .get(&key)
            .is_some_and(|previous| previous.spec != token.spec)
        {
            return Err(CatalogError::InvalidReference);
        }
        tokens.entry(key).or_insert(token);
    }
    Ok(tokens)
}

/// The traits that the ability's mechanic, layer and level range state.
fn add_printed_traits(
    ability: &CompiledAbility,
    source_name: &str,
    traits: &mut BTreeSet<AbilityTrait>,
) {
    // The engine attaches an Aura spell to its target as it
    // resolves (rule 608.3b).
    if ability.mechanic_id == crate::catalog_builder::display::NODE_ENCHANT {
        traits.insert(AbilityTrait::AuraSpell);
    }
    if matches!(
        ability.mechanic_id.as_str(),
        "attachment.reconfigure_attach" | "attachment.reconfigure_detach"
    ) {
        traits.insert(AbilityTrait::Reconfigure);
    }
    traits.extend(card_name_self_reference_trait(ability, source_name));
    // A source characteristic definition applies before other effects in
    // its layer, including while its source is outside the battlefield.
    if defines_own_characteristics(ability) {
        traits.insert(AbilityTrait::CharacteristicDefining);
    }
    if ability.solved {
        traits.insert(AbilityTrait::Solved);
    }
    if let Some(level) = ability.class_level {
        traits.insert(AbilityTrait::ClassLevel(level));
    }
    if let Some((minimum, maximum)) = ability.level_range {
        traits.insert(AbilityTrait::LevelRange { minimum, maximum });
    }
}

fn ability_program_count(ability: &CompiledAbility) -> usize {
    1 + ability
        .modes
        .iter()
        .enumerate()
        .filter(|(index, mode)| *index != 0 || mode.program != ability.program)
        .count()
        + usize::from(ability.activation_cost_adjustment.is_some())
        + usize::from(programs::stated_x(ability).is_some())
        + usize::from(ability.static_value.is_some())
        + programs::static_selector_bound_count(ability)
        + usize::from(ability.payment_preparation_program.is_some())
        + usize::from(ability.payment_alternate_program.is_some())
        + usize::from(ability.event_body.is_some())
        + target_values::count(ability)
        + usize::from(
            ability
                .spec
                .mode_choice
                .as_ref()
                .and_then(|choice| choice.extension.maximum_condition.as_ref())
                .and_then(crate::ModeCountSpec::program)
                .is_some(),
        )
}

fn is_linked_companion(ability: &CompiledAbility) -> bool {
    ability
        .link
        .is_some_and(|link| link.role == AbilityLinkRole::Pair)
}

/// The ledger owner of a card's rows: its official or authored identity.
fn card_owner(card: &crate::NormalizedCard) -> String {
    match &card.local_id {
        Some(local) => format!(
            "local:{}:{}:{}",
            local.namespace, local.card, local.revision
        ),
        None => format!("card:{}", card.oracle_id),
    }
}

pub(super) fn validate_oracle_ids(cards: &[CompiledCard]) -> Result<(), CatalogError> {
    let mut identities = BTreeSet::new();
    for card in cards {
        let identity = crate::card_identity(&card.card.oracle_id, card.card.local_id.as_ref())
            .ok_or(CatalogError::InvalidReference)?;
        if !identities.insert(identity) {
            return Err(match identity {
                crate::CardIdentity::Oracle(_) => CatalogError::DuplicateOracleId,
                crate::CardIdentity::Local(_) => CatalogError::DuplicateLocalCardId,
            });
        }
    }
    Ok(())
}

pub(super) fn collect_registries(
    cards: &[CompiledCard],
    ruleset: &Ruleset,
    parent: Option<&SemanticRegistries>,
) -> Result<SemanticRegistries, CatalogError> {
    let mut supertypes = BTreeSet::new();
    let mut card_types = BTreeSet::new();
    let mut subtypes = BTreeSet::new();
    let mut keywords = BTreeSet::new();
    crate::semantics::collect_counter_keywords(cards, &mut keywords, Some(ruleset));
    let mut mechanics = BTreeSet::new();
    let mut card_names = BTreeSet::new();
    for card in cards {
        card_names.insert(card.card.name.clone());
        card_names.extend(card.selection_names.iter().cloned());
        card_names.extend(
            card.card
                .components
                .iter()
                .map(|component| component.name.clone()),
        );
        keywords.extend(card.card.keywords.iter().cloned());
        crate::token_vocabulary::extend(
            &card.tokens,
            &mut card_names,
            &mut card_types,
            &mut subtypes,
            &mut keywords,
            &mut supertypes,
        );
        mechanics.extend(
            card.all_abilities()
                .map(|ability| ability.mechanic_id.clone()),
        );
        for ability in card.all_abilities() {
            // A card that gains suspend gets haste as it is cast (702.62a).
            if ability.mechanic_id == "internal.gained_suspend" {
                keywords.insert("Haste".to_owned());
            }
            if let Some(cleave) = ability
                .spec
                .mode_choice
                .as_ref()
                .and_then(|choice| choice.extension.cleave.as_ref())
            {
                mechanics.insert(cleave.mechanic.clone());
            }
            if ability.changes_text_words(TextWordDomain::BasicLandType) {
                subtypes
                    .extend(["Plains", "Island", "Swamp", "Mountain", "Forest"].map(str::to_owned));
                keywords.extend(
                    [
                        "Plainswalk",
                        "Islandwalk",
                        "Swampwalk",
                        "Mountainwalk",
                        "Forestwalk",
                    ]
                    .map(str::to_owned),
                );
            }
            if ability.mechanic_id == "keyword.exalted" {
                keywords.insert("Exalted".to_owned());
            }
            card_names.extend(ability.referenced_tokens().map(|token| token.name.clone()));
            keywords.extend(
                ability
                    .referenced_keywords()
                    .map(|keyword| keyword.oracle_name().to_owned()),
            );
            card_types.extend(
                ability
                    .spec
                    .referenced_permanent_types()
                    .map(|value| value.oracle_name().to_owned()),
            );
            card_types.extend(ability.spec.referenced_card_type_names().map(str::to_owned));
            let (characteristic_types, characteristic_subtypes, spell_types) =
                ability.node_characteristic_vocabulary();
            card_types.extend(
                characteristic_types
                    .into_iter()
                    .map(|kind| kind.oracle_name().to_owned()),
            );
            card_types.extend(spell_types.into_iter().map(str::to_owned));
            subtypes.extend(characteristic_subtypes);
            if let Some(selector) = &ability.static_selector {
                card_types.extend(
                    selector
                        .permanent_types
                        .iter()
                        .chain(&selector.excluded_permanent_types)
                        .map(|kind| kind.oracle_name().to_owned()),
                );
                subtypes.extend(selector.subtypes.iter().cloned());
                subtypes.extend(
                    selector
                        .predicate
                        .iter()
                        .flat_map(|predicate| predicate.subtypes())
                        .map(str::to_owned),
                );
                supertypes.extend(selector.supertype.map(|kind| kind.oracle_name().to_owned()));
            }
            if let Some(condition) = &ability.static_condition {
                card_types.extend(
                    condition
                        .graveyard_card_types()
                        .iter()
                        .map(|ty| ty.oracle_name().to_owned()),
                );
                card_types.extend(
                    crate::ability_references::condition_permanent_types(condition)
                        .into_iter()
                        .map(|kind| kind.oracle_name().to_owned()),
                );
                subtypes.extend(
                    crate::ability_references::condition_subtypes(condition)
                        .into_iter()
                        .map(str::to_owned),
                );
                let mut current = condition;
                while let crate::EffectCondition::Not(inner) = current {
                    current = inner;
                }
                if matches!(
                    current,
                    crate::EffectCondition::SourceControllerControlsSnowLand
                ) {
                    supertypes.insert("Snow".to_owned());
                }
            }
            if ability.needs_implicit_creature_type() {
                card_types.insert("Creature".to_owned());
            }
            if let Ok(Some(choice)) =
                vizier_content_magic::decode_entry_characteristics(&ability.program)
            {
                subtypes.extend(
                    choice
                        .options
                        .into_iter()
                        .filter_map(|option| option.add_subtype),
                );
            }
            subtypes.extend(ability.referenced_subtypes().map(str::to_owned));
            subtypes.extend(
                ability
                    .display
                    .iter()
                    .flat_map(display::subtypes)
                    .map(str::to_owned),
            );
            if let Some(subtype) = crate::compiler_draw_life::subtype(&ability.spec) {
                subtypes.insert(subtype.to_owned());
            }
            supertypes.extend(ability.spec.referenced_supertypes().map(str::to_owned));
            supertypes.extend(ability.node_constant_supertypes().map(str::to_owned));
        }
        for face in &card.card.faces {
            // Bestow adds the Aura subtype only while bestowed (702.103).
            if face.bestow_cost.is_some() {
                subtypes.insert("Aura".to_owned());
            }
            crate::compiler_splice::collect(
                &face.splice,
                &mut card_types,
                &mut subtypes,
                &mut supertypes,
            );
            crate::compiler_suspend::collect_keywords(face.suspend.as_ref(), &mut keywords);
            crate::compiler_buyback::collect_costs(
                &face.kicker_additional_costs,
                &mut card_types,
                &mut subtypes,
                &mut supertypes,
            );
            crate::compiler_buyback::collect_costs(
                &face.flashback_additional_costs,
                &mut card_types,
                &mut subtypes,
                &mut supertypes,
            );
            crate::compiler_buyback::collect_costs(
                &face.freerunning_additional_costs,
                &mut card_types,
                &mut subtypes,
                &mut supertypes,
            );
            crate::compiler_buyback::collect(
                face.buyback.as_ref(),
                &mut card_types,
                &mut subtypes,
                &mut supertypes,
            );
            card_names.insert(face.name.clone());
            supertypes.extend(face.type_line.supertypes.iter().cloned());
            card_types.extend(face.type_line.card_types.iter().cloned());
            subtypes.extend(face.type_line.subtypes.iter().cloned());
        }
    }
    Ok(SemanticRegistries {
        supertypes: SemanticRegistry::from_ruleset_extending(
            ruleset,
            SemanticNamespace::Supertype,
            &supertypes,
            parent.map(|registries| &registries.supertypes),
        )?,
        card_types: SemanticRegistry::from_ruleset_extending(
            ruleset,
            SemanticNamespace::CardType,
            &card_types,
            parent.map(|registries| &registries.card_types),
        )?,
        subtypes: SemanticRegistry::from_ruleset_extending(
            ruleset,
            SemanticNamespace::Subtype,
            &subtypes,
            parent.map(|r| &r.subtypes),
        )?,
        keywords: SemanticRegistry::from_ruleset_extending(
            ruleset,
            SemanticNamespace::KeywordAbility,
            &keywords,
            parent.map(|registries| &registries.keywords),
        )?,
        mechanics: SemanticRegistry::from_ruleset_extending(
            ruleset,
            SemanticNamespace::Mechanic,
            &mechanics,
            parent.map(|registries| &registries.mechanics),
        )?,
        card_names: SemanticRegistry::from_ruleset_extending(
            ruleset,
            SemanticNamespace::CardName,
            &card_names,
            parent.map(|registries| &registries.card_names),
        )?,
    })
}

fn registered_type_line(
    registries: &SemanticRegistries,
    source: &crate::source::TypeLine,
) -> Result<TypeLine, CatalogError> {
    Ok(TypeLine {
        supertypes: source
            .supertypes
            .iter()
            .map(|value| registry_id(&registries.supertypes, value))
            .collect::<Result<_, _>>()?,
        card_types: source
            .card_types
            .iter()
            .map(|value| registry_id(&registries.card_types, value))
            .collect::<Result<_, _>>()?,
        subtypes: source
            .subtypes
            .iter()
            .map(|value| registry_id(&registries.subtypes, value))
            .collect::<Result<_, _>>()?,
    })
}

fn registry_id<K>(
    registry: &SemanticRegistry<K>,
    external_id: &str,
) -> Result<DenseId<K>, CatalogError> {
    registry
        .id_for(external_id)
        .ok_or(CatalogError::InvalidReference)
}

fn parse_mana_kind(value: &str) -> Result<ManaKind, CatalogError> {
    match value {
        "W" => Ok(ManaKind::White),
        "U" => Ok(ManaKind::Blue),
        "B" => Ok(ManaKind::Black),
        "R" => Ok(ManaKind::Red),
        "G" => Ok(ManaKind::Green),
        "C" => Ok(ManaKind::Colorless),
        _ => Err(CatalogError::UnsupportedManaSymbol),
    }
}

fn parse_mana_kinds(values: &[String]) -> Result<Vec<ManaKind>, CatalogError> {
    values.iter().map(|value| parse_mana_kind(value)).collect()
}

fn face_produced_mana(
    face: &crate::source::NormalizedFace,
) -> Result<Option<Vec<ManaKind>>, CatalogError> {
    if let Some(values) = face.produced_mana.as_deref() {
        return parse_mana_kinds(values).map(Some);
    }
    let values = face
        .type_line
        .subtypes
        .iter()
        .filter_map(|subtype| match subtype.as_str() {
            "Plains" => Some(ManaKind::White),
            "Island" => Some(ManaKind::Blue),
            "Swamp" => Some(ManaKind::Black),
            "Mountain" => Some(ManaKind::Red),
            "Forest" => Some(ManaKind::Green),
            _ => None,
        })
        .collect::<Vec<_>>();
    Ok((!values.is_empty()).then_some(values))
}

fn parse_colors(values: &[String]) -> Result<ColorSet, CatalogError> {
    let mut colors = ColorSet::default();
    for value in values {
        insert_kind(&mut colors, parse_mana_kind(value)?);
    }
    Ok(colors)
}

struct AbilityShape {
    kind: AbilityKind,
    active_zones: ZonePredicate,
    activation: Option<ActivationDefinition>,
    additional_costs: Vec<AdditionalCostDefinition>,
    target_count_cost_increase: Option<TargetCountCostIncreaseDefinition>,
    trigger: Option<TriggerDefinition>,
    resolution_payment: Option<ResolutionPaymentDefinition>,
    resolution_sacrifice: Option<ResolutionSacrificeDefinition>,
    resolution_object_choice: Option<ResolutionObjectChoiceDefinition>,
    resolution_objects: Vec<ResolutionObjectDefinition>,
    resolution_mana_spend_restrictions: Vec<crate::ManaSpendRestrictionDefinition>,
    static_contributions: Vec<StaticContribution>,
    targets: Vec<TargetGroupDefinition>,
    traits: BTreeSet<AbilityTrait>,
    programs: AbilityPrograms,
}

#[derive(Clone, Copy)]
struct PrimaryProgramIds {
    resolution: ProgramId,
    kind: ProgramKind,
    condition: Option<ProgramId>,
    payment_preparation: Option<ProgramId>,
    payment_alternate: Option<ProgramId>,
}

fn trigger_definition(
    spec: &AbilitySpec,
    captures: Option<&[crate::TriggerCapture]>,
    (condition_program, values): (Option<ProgramId>, &[ProgramId]),
    registries: &SemanticRegistries,
) -> Result<Option<TriggerDefinition>, CatalogError> {
    spec.trigger
        .as_ref()
        .map(|trigger| {
            let observation = trigger
                .observation_condition
                .as_ref()
                .and_then(crate::TriggerObservationCondition::observation);
            Ok(TriggerDefinition {
                event: trigger.event,
                additional_events: trigger.additional_events.clone(),
                step: trigger.step,
                source_tap_condition: trigger.source_tap_condition,
                activation_cost_filter: trigger.activation_cost_filter,
                activation_kind_filter: trigger.activation_kind_filter,
                condition_program,
                observation_condition: observation
                    .filter(|condition| !matches!(condition, crate::TriggerObservationCondition::ControlledCombatDamageSourceSubtype(_)))
                    .map(|condition| trigger_observation::lower(registries, condition))
                    .transpose()?,
                intervening_condition: trigger
                    .intervening_condition
                    .as_ref()
                    .filter(|condition| {
                        !matches!(
                            condition,
                            TriggerConditionSpec::SpellManaSpentGreaterThanSourcePowerOrToughness
                            | TriggerConditionSpec::EnteringCreatureGreaterPowerOrToughness
                            | TriggerConditionSpec::SourceToughnessAtMost(_)
                            | TriggerConditionSpec::DepartedObjectHadCounters
                                | TriggerConditionSpec::Program(_)
                                | TriggerConditionSpec::UniqueGreatestLifePlayerExists
                                | TriggerConditionSpec::PermanentCountParity { .. }
                                | TriggerConditionSpec::SourceControllerPermanentLeftBattlefieldThisTurn
                                | TriggerConditionSpec::SourceControllerCelebration
                                | TriggerConditionSpec::SourceControllerAttackedThisTurn
                                | TriggerConditionSpec::SourceControllerDidNotAttackThisTurn
                                | TriggerConditionSpec::OpponentControlsMoreLands
                                | TriggerConditionSpec::All(_)
                                | TriggerConditionSpec::MatchingPermanentsExist { .. }
                                | TriggerConditionSpec::AttachedObjectHasRelatedPermanent { .. }
                                | TriggerConditionSpec::MeldPartners
                        )
                    })
                    .map(|condition| trigger_condition_definition(registries, condition))
                    .transpose()?,
                from_zone: trigger.from_zone,
                to_zone: trigger.to_zone,
                zone_change_reason: trigger.zone_change_reason,
                object_filter: trigger
                    .object_filter
                    .as_ref()
                    .map(|predicate| {
                        target_predicate_reading(registries, predicate, &mut values.iter().copied())
                    })
                    .transpose()?,
                controller_scope: trigger.controller_scope,
                exclude_source: trigger.exclude_source,
                subject: match observation {
                    Some(crate::TriggerObservationCondition::ControlledCombatDamageSourceSubtype(name)) => {
                        if trigger.subject != crate::TriggerSubject::Any
                            || trigger.event != crate::TriggerEventKind::Damage
                            || trigger.controller_scope != crate::TriggerControllerScope::SourceController
                            || trigger.object_filter != Some(crate::TargetSpecPredicate::Player)
                            || trigger.exclude_source
                        {
                            return Err(CatalogError::InvalidReference);
                        }
                        vizier_content_magic::TriggerSubject::ControlledCreatureSubtypeCombatDamage(
                            registry_id(&registries.subtypes, name)?,
                        )
                    }
                    _ => trigger.subject,
                },
                captures: captures.map_or_else(
                    || trigger_captures::for_spec(spec, trigger),
                    <[crate::TriggerCapture]>::to_vec,
                ),
            })
        })
        .transpose()
}

/// The traits that change what the announcement of the ability may choose.
fn announcement_traits(ability: &CompiledAbility) -> impl Iterator<Item = AbilityTrait> {
    let distinct = ability
        .spec
        .mode_choice
        .as_ref()
        .is_some_and(|choice| choice.extension.distinct_players);
    [
        distinct.then_some(AbilityTrait::ModesTargetDifferentPlayers),
        divides(
            &ability.program,
            vizier_content_magic::COUNTED_DIVISION_TOTAL,
        )
        .then_some(AbilityTrait::DistributesCountAmongTargets),
        divides(
            &ability.program,
            vizier_content_magic::COUNTED_DIVISION_AT_MOST,
        )
        .then_some(AbilityTrait::DistributesUpToCountAmongTargets),
        ability.x_not_zero.then_some(AbilityTrait::XNotZero),
        ability
            .resolves_with_illegal_targets
            .then_some(AbilityTrait::ResolvesWithIllegalTargets),
        ability
            .chosen_cost_objects
            .map(AbilityTrait::ChosenCostObjects),
    ]
    .into_iter()
    .flatten()
}

/// Whether a division of the program states that its total was counted as
/// the ability was announced.
fn divides(program: &vizier_rules::Program, counted: i64) -> bool {
    use vizier_rules::Operation;
    fn totals(operations: &[Operation], out: &mut Vec<vizier_rules::Register>) {
        for operation in operations {
            if let Operation::Simultaneous { operations, .. }
            | Operation::ForEach { operations, .. } = operation
            {
                totals(operations, out);
            } else if let Operation::ProposeEvent {
                kind: vizier_rules::ProposalKind::Damage,
                inputs,
            } = operation
                && let [_, _, _, total] = inputs.as_slice()
            {
                out.push(*total);
            } else if let Operation::ApplyAction {
                kind: vizier_rules::ActionKind::DistributeCounters,
                inputs,
                ..
            } = operation
                && let Some(total) = inputs.get(2)
            {
                out.push(*total);
            } else if let Operation::Query {
                kind: vizier_rules::QueryKind::AnnouncedShare,
                inputs,
                ..
            } = operation
                && let [_, _, _, total] = inputs.as_slice()
            {
                out.push(*total);
            }
        }
    }
    let mut divided = Vec::new();
    totals(&program.operations, &mut divided);
    program.operations.iter().any(|operation| {
        matches!(operation, Operation::ConstInt { out, value }
            if *value == counted && divided.contains(out))
    })
}

fn static_condition(
    ability: &CompiledAbility,
    program: Option<ProgramId>,
    registries: &SemanticRegistries,
) -> Result<Option<vizier_content_magic::PermanentSetCondition>, CatalogError> {
    ability
        .static_condition
        .as_ref()
        .map(|condition| {
            crate::compiler_permanent_condition::lower_static(registries, condition, program)
        })
        .transpose()
}

fn ability_shape_from_spec(
    ability: &CompiledAbility,
    programs: PrimaryProgramIds,
    activation_cost: Option<super::CostExprId>,
    resolution_payment_cost: Option<ResolutionPaymentCost>,
    target_count_cost: Option<super::CostExprId>,
    (continuous_programs, target_values, trigger_values): (
        &[ProgramId],
        &[ProgramId],
        &[ProgramId],
    ),
    registries: &SemanticRegistries,
) -> Result<AbilityShape, CatalogError> {
    let spec = &ability.spec;
    let captures = ability.trigger_captures.as_deref();
    if (captures.is_some() || ability.trigger_optional) && spec.trigger.is_none() {
        return Err(CatalogError::InvalidReference);
    }
    let activation = activation_definition(spec.activation.as_ref(), activation_cost, registries)?;
    let additional_costs = additional_cost_definitions(spec, registries)?;
    let target_count_cost_increase = spec.target_count_cost_increase.as_ref().map(|increase| {
        TargetCountCostIncreaseDefinition {
            free_targets: increase.free_targets,
            cost: target_count_cost.expect("target-count cost was built"),
        }
    });
    let trigger = trigger_definition(
        spec,
        captures,
        (programs.condition, trigger_values),
        registries,
    )?;
    let resolution_payment =
        spec.resolution_payment
            .as_ref()
            .map(|payment| ResolutionPaymentDefinition {
                cost: resolution_payment_cost.expect("resolution payment cost was built"),
                payer: payment.payer,
                effect_on: payment.effect_on,
                preparation_program: programs.payment_preparation,
                alternate_program: programs.payment_alternate,
            });
    let resolution_sacrifice = spec
        .resolution_sacrifice
        .as_ref()
        .map(|sacrifice| {
            Ok(ResolutionSacrificeDefinition {
                unless_opponent_counters: sacrifice.unless_opponent_counters,
                predicate: target_predicate(registries, &sacrifice.predicate)?,
                controller: sacrifice.controller,
                chooser: sacrifice.chooser,
                exclude_source: sacrifice.exclude_source,
                source_only: sacrifice.source_only,
                minimum: sacrifice.minimum,
                effect_on: sacrifice.effect_on,
            })
        })
        .transpose()?;
    let resolution_object_choice = spec
        .resolution_object_choice
        .as_ref()
        .map(|choice| programs::resolution_object_choice(registries, choice))
        .transpose()?;
    let resolution_objects = resolution_object_definitions(&spec.resolution_objects);
    let resolution_mana_spend_restrictions =
        mana_spend_restrictions::link(registries, &spec.resolution_mana_spend_restrictions)?;
    let targets = target_groups(registries, &spec.targets, target_values)?;
    let static_contributions = if let Some(selector) = &ability.static_selector {
        if spec.kind != AbilityKind::Static
            || programs.kind != vizier_rules::ProgramKind::ContinuousContribution
            || !continuous_programs.is_empty()
            || !spec.effects.is_empty()
        {
            return Err(CatalogError::InvalidReference);
        }
        vec![StaticContribution {
            program: programs.resolution,
            layer: None,
            // Its program joins the catalog after this shape is built.
            value: None,
            condition: static_condition(ability, programs.condition, registries)?,
            selector: static_selector_definition_deferred(registries, selector)?,
        }]
    } else {
        if ability.static_condition.is_some() {
            return Err(CatalogError::InvalidReference);
        }
        static_contributions(
            spec,
            programs.resolution,
            continuous_programs,
            programs.condition,
            registries,
        )?
    };
    let mut traits = match spec.kind {
        AbilityKind::Spell => BTreeSet::from([AbilityTrait::SpellAbility]),
        AbilityKind::Activated
            if spec
                .activation
                .as_ref()
                .is_some_and(|value| value.mana_ability) =>
        {
            BTreeSet::from([AbilityTrait::ManaAbility])
        }
        AbilityKind::Activated => BTreeSet::new(),
        AbilityKind::Triggered => BTreeSet::from([AbilityTrait::TriggeredAbility]),
        AbilityKind::Static => BTreeSet::from([AbilityTrait::StaticAbility]),
    };
    if spec.trigger.as_ref().is_some_and(|trigger| {
        trigger.event == crate::TriggerEventKind::AbilityActivated
            && ((trigger
                .activation_kind_filter
                .observes_production(trigger.activation_cost_filter)
                && spec.targets.is_empty()
                && adds_mana_immediately(&ability.program))
                || spec.effects.iter().any(|effect| {
                    matches!(
                        effect,
                        EffectSpec::TriggerPlayerChange {
                            effect: crate::TriggerEffect::AddMana { .. }
                                | crate::TriggerEffect::AddManaOfProducedKind { .. }
                                | crate::TriggerEffect::AddManaOfSourceChosenColor { .. }
                                | crate::TriggerEffect::MayAddManaForSnowLand { .. }
                        } | EffectSpec::ManaProduction {
                            amount: Some(_),
                            ..
                        }
                    )
                }))
    }) {
        traits.insert(AbilityTrait::ManaAbility);
    }
    if spec
        .activation
        .as_ref()
        .is_some_and(|activation| activation.loyalty_cost.is_some())
    {
        traits.insert(AbilityTrait::LoyaltyAbility);
    }
    if spec.effects.contains(&EffectSpec::AuraAttachment) {
        traits.insert(AbilityTrait::AuraSpell);
    }
    if ability.uses_attached_object || spec.uses_attached_object() {
        traits.insert(AbilityTrait::UsesAttachedObject);
    }
    if crate::modal_x_targets::ability_shape(ability) != crate::modal_x_targets::Shape::Mixed
        && matches!(
            spec.targets.as_slice(),
            [target] if target.count_binding == crate::TargetCountBinding::ExactlyChosenX
        )
    {
        traits.insert(AbilityTrait::TargetsEqualChosenX);
    }
    match spec.variable_definition {
        Some(crate::VariableDefinition::OpponentGraveyardArtifactOrCreatureCards) => {
            traits.insert(AbilityTrait::ChosenXEqualsOpponentGraveyardArtifactOrCreatureCount);
        }
        None => {}
    }
    // The distribution action consumes the announced X and group shares
    // on both compilation paths. Preserve the trait used by 601.2d. A
    // printed total is read from the program instead.
    if ability.program.operations.iter().any(|op| {
        matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: vizier_rules::ActionKind::DistributeCounters,
                inputs,
                ..
            } if inputs
                .get(2)
                .is_some_and(|total| ability.program.parameters.contains(total))
        )
    }) {
        traits.insert(AbilityTrait::DistributesChosenXAmongTargets);
    }
    traits.extend(announcement_traits(ability));
    if spec.effects.as_slice() == [EffectSpec::AttachTargetToTarget] && spec.targets.len() == 2 {
        traits.insert(AbilityTrait::AttachesTargetToTarget);
    }
    if spec
        .activation
        .as_ref()
        .is_some_and(|activation| activation.equip)
    {
        traits.insert(AbilityTrait::Equip);
    }
    if ability.trigger_optional || has_optional_resolution(spec) {
        traits.insert(AbilityTrait::OptionalResolution);
    }
    if spec
        .mode_choice
        .as_ref()
        .is_some_and(|choice| choice.extension.choose_on_resolution)
    {
        traits.insert(AbilityTrait::ChooseModesOnResolution);
    }
    if ability.rampage {
        traits.insert(AbilityTrait::Rampage);
    }
    if spec.trigger.as_ref().is_some_and(|trigger| {
        trigger
            .observation_condition
            .as_ref()
            .is_some_and(crate::TriggerObservationCondition::once_each_turn)
    }) {
        traits.insert(AbilityTrait::TriggerOnceEachTurn);
    }
    if let Some(crate::TriggerObservationCondition::UseLimit(limit, _)) = spec
        .trigger
        .as_ref()
        .and_then(|trigger| trigger.observation_condition.as_ref())
    {
        traits.insert(if limit.each_turn {
            AbilityTrait::TriggerTimesEachTurn(limit.uses)
        } else {
            AbilityTrait::TriggerOnlyOnce
        });
    }
    let programs = ability_programs(spec.kind, programs)?;
    Ok(AbilityShape {
        kind: spec.kind,
        active_zones: ZonePredicate {
            zones: spec.active_zones.clone(),
        },
        activation,
        additional_costs,
        target_count_cost_increase,
        trigger,
        resolution_payment,
        resolution_sacrifice,
        resolution_object_choice,
        resolution_objects,
        resolution_mana_spend_restrictions,
        static_contributions,
        targets,
        traits,
        programs,
    })
}

/// The programs of a shape, by the slot that each kind of ability fills.
fn ability_programs(
    kind: AbilityKind,
    programs: PrimaryProgramIds,
) -> Result<AbilityPrograms, CatalogError> {
    Ok(match kind {
        AbilityKind::Static => match programs.kind {
            // A resolution program is an operation that the entry runs first.
            ProgramKind::Replacement | ProgramKind::TriggerResolution => AbilityPrograms {
                // An entry can ask a condition of its own.
                condition: programs.condition,
                replacement: Some(programs.resolution),
                ..AbilityPrograms::default()
            },
            ProgramKind::ContinuousContribution => AbilityPrograms {
                // A cost rule can ask a condition of its own.
                condition: programs.condition,
                continuous: vec![programs.resolution],
                ..AbilityPrograms::default()
            },
            ProgramKind::Resolution
            | ProgramKind::ActivatedCost
            | ProgramKind::TriggerCondition
            | ProgramKind::StateBasedAction
            | ProgramKind::ProjectionContribution
            | ProgramKind::TriggerEventCondition => return Err(CatalogError::InvalidReference),
        },
        AbilityKind::Spell | AbilityKind::Activated | AbilityKind::Triggered => AbilityPrograms {
            condition: programs.condition,
            resolution: Some(programs.resolution),
            ..AbilityPrograms::default()
        },
    })
}

/// Whether the program of a triggered ability adds mana, of a fixed kind or of
/// a color that the player names.
/// Only a trigger that could add mana is a mana ability (rule 605.1b).
pub(crate) fn adds_mana_immediately(program: &vizier_rules::Program) -> bool {
    [
        vizier_rules::ActionKind::AddResource,
        vizier_rules::ActionKind::ProduceColoredMana,
    ]
    .into_iter()
    .any(|kind| {
        program
            .required_capabilities
            .contains(&vizier_rules::Capability::CoreAction(kind))
    })
}

fn activation_definition(
    activation: Option<&crate::ActivationSpec>,
    mana_cost: Option<super::CostExprId>,
    registries: &SemanticRegistries,
) -> Result<Option<ActivationDefinition>, CatalogError> {
    activation
        .map(|activation| {
            Ok(ActivationDefinition {
                loyalty_cost: activation.loyalty_cost,
                mana_cost,
                dynamic_mana_cost: activation.dynamic_mana_cost,
                variable_mana_cost_counter: activation.variable_mana_cost_counter,
                variable_mana_cost_value: None,
                taps_source: activation.taps_source,
                untaps_source: activation.untaps_source,
                source_disposition: activation.source_disposition,
                source_counter_cost: activation.source_counter_cost.map(|cost| {
                    crate::SourceCounterCostDefinition {
                        counter: cost.counter,
                        count: cost.count,
                    }
                }),
                is_mana_ability: activation.mana_ability,
                notes_mana_kind_slot: activation.notes_mana_kind_slot,
                mana_kind_choices: activation
                    .mana_kind_choices
                    .iter()
                    .copied()
                    .map(mana_color_kind)
                    .collect(),
                mana_spend_restrictions: mana_spend_restrictions::link(
                    registries,
                    &activation.mana_spend_restrictions,
                )?,
                timing: activation.timing,
                conditions: crate::compiler_activation_graveyard::link_conditions(
                    activation, registries,
                )?,
                tracking: activation.tracking,
                authority: activation.authority,
                cost_adjustment: None,
                mana_colors_among: None,
            })
        })
        .transpose()
}

include!("catalog_builder_trigger_condition.rs");
include!("catalog_builder_static_selector.rs");

include!("catalog_builder_mana_kind.rs");

#[path = "catalog_builder_syntax.rs"]
mod syntax;
