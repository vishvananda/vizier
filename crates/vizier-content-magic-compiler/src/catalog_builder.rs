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
    ManaSymbol, ModeChoiceDefinition, ModeDefinition, NumberExpr, NumberVariable, PermanentType,
    PrintingDefinition, PrintingId, ProgramId, ResolutionNumberExpression,
    ResolutionObjectChoiceDefinition, ResolutionObjectDefinition, ResolutionPaymentCost,
    ResolutionPaymentDefinition, ResolutionSacrificeDefinition, SemanticRegistries,
    SemanticRegistry, StaticContribution, StaticPermanentSelector, StaticSelectorDefinition,
    TargetCharacteristic, TargetCharacteristicComparison, TargetComparison,
    TargetControllerRelation, TargetCountCostIncreaseDefinition, TargetGroupDefinition,
    TargetOwnerRelation, TargetPredicate, TokenDefId, TokenDefinition, TriggerConditionDefinition,
    TriggerDefinition, TypeLine, ZonePredicate,
};
use crate::token_key::TokenKey;
use crate::{
    AbilityOwner, AbilitySpec, CompiledToken, EffectSpec, TargetSpecPredicate, TextWordDomain,
    TriggerConditionSpec,
};
use std::collections::{BTreeMap, BTreeSet};
use vizier_core::DenseId;
use vizier_rules::{Program, Ruleset, SemanticNamespace};
#[path = "catalog_builder_entry.rs"]
mod entry;
#[path = "catalog_builder_mode_continuous.rs"]
mod mode_continuous;
#[path = "catalog_builder_numbers.rs"]
mod numbers;
use numbers::parse_number;
#[path = "catalog_builder_optional_resolution.rs"]
mod optional_resolution;
use optional_resolution::has_optional_resolution;
#[path = "catalog_builder_programs.rs"]
mod programs;
use programs::{
    push_mode_programs, push_optional_program, push_resolution_payment_cost,
    resolution_object_definitions,
};
#[path = "catalog_builder_targets.rs"]
mod targets;
#[path = "catalog_builder_trigger_captures.rs"]
mod trigger_captures;
use targets::{card_type_ids, target_groups, target_predicate};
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
    assemble(cards, ruleset, false).map(|(catalog, _)| catalog)
}
pub(crate) fn build_catalog_with_syntax(
    cards: Vec<CompiledCard>,
    ruleset: &Ruleset,
) -> Result<(DefinitionCatalog, Vec<crate::AbilityBinding>), CatalogError> {
    assemble(cards, ruleset, true)
}
fn assemble(
    mut cards: Vec<CompiledCard>,
    ruleset: &Ruleset,
    retain_syntax: bool,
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
    let registries = collect_registries(&cards, ruleset, None)?;
    CatalogBuilder::new(registries, retain_syntax).build(cards)
}
pub(super) struct CatalogBuilder {
    catalog: CatalogAssembler,
    syntax: Option<Vec<crate::AbilityBinding>>,
    token_ids: BTreeMap<TokenKey, TokenDefId>,
    emblems: BTreeMap<crate::LocalCardId, CardDefId>,
    emblem_bindings: BTreeMap<(FaceDefId, u32), CardDefId>,
    conjure_definitions: BTreeMap<String, CardDefId>,
    deferred_continuous_programs: Vec<Program>,
    deferred_condition_programs: Vec<Program>,
    deferred_linked_abilities: Vec<(CompiledAbility, AbilityOwner, String)>,
    continuous_program_start: usize,
    condition_program_start: usize,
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
            deferred_continuous_programs: Vec::new(),
            deferred_condition_programs: Vec::new(),
            deferred_linked_abilities: Vec::new(),
            continuous_program_start: 0,
            condition_program_start: 0,
        }
    }
    pub(super) fn build(
        mut self,
        cards: Vec<CompiledCard>,
    ) -> Result<(DefinitionCatalog, Vec<crate::AbilityBinding>), CatalogError> {
        let tokens = collect_tokens(&cards)?;
        let abilities = cards
            .iter()
            .flat_map(|card| &card.abilities)
            .chain(tokens.values().flat_map(|token| &token.abilities));
        self.continuous_program_start =
            self.catalog.program_count() + base_program_count(abilities.clone());
        self.condition_program_start =
            self.catalog.program_count() + program_count_without_conditions(abilities);
        for (offset, compiled) in cards.iter().enumerate() {
            if compiled.card.layout == crate::Layout::Emblem
                && let Some(local) = &compiled.card.local_id
                && self
                    .emblems
                    .insert(local.clone(), dense_id(self.catalog.card_count() + offset)?)
                    .is_some()
            {
                return Err(CatalogError::InvalidReference);
            }
        }
        self.index_conjure_definitions(&cards)?;
        self.add_tokens(&tokens)?;
        for card in cards {
            self.add_card(card)?;
        }
        if self.catalog.program_count() != self.continuous_program_start {
            return Err(CatalogError::InvalidReference);
        }
        self.catalog
            .append_programs(&mut self.deferred_continuous_programs);
        let deferred_linked_abilities = std::mem::take(&mut self.deferred_linked_abilities);
        for (ability, owner, source_name) in deferred_linked_abilities {
            if !ability.continuous_programs.is_empty() {
                return Err(CatalogError::InvalidReference);
            }
            self.add_abilities(std::iter::once(&ability), owner, &source_name, false)?;
        }
        if self.catalog.program_count() != self.condition_program_start {
            return Err(CatalogError::InvalidReference);
        }
        self.catalog
            .append_programs(&mut self.deferred_condition_programs);
        let catalog = crate::compiler_initiative::link_rules(self.catalog.finish()?);
        let syntax =
            crate::catalog_ability_syntax::bind(self.syntax.unwrap_or_default(), &catalog)?;
        Ok((catalog, syntax))
    }
    fn index_conjure_definitions(&mut self, cards: &[CompiledCard]) -> Result<(), CatalogError> {
        let pending = cards
            .iter()
            .flat_map(CompiledCard::all_abilities)
            .filter_map(|ability| crate::compiler_named_conjure::name(&ability.spec))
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
                    .insert(name.clone(), dense_id(self.catalog.card_count() + offset)?)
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
        let card_id: CardDefId = dense_id(self.catalog.card_count())?;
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
        let printing: PrintingId = dense_id(self.catalog.printing_count())?;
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
            deck_restrictions: compiled.card.deck_restrictions,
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
        let face_id: FaceDefId = dense_id(self.catalog.face_count())?;
        let cost_id: CostExprId = dense_id(self.catalog.cost_count())?;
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
                let id: CostExprId = dense_id(self.catalog.cost_count())?;
                self.catalog.push_cost(cost.mana_cost.clone());
                Ok(crate::KickerCost {
                    mana_cost: id,
                    repeatable: cost.repeatable,
                })
            })
            .transpose()?;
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
                && crate::compiler_emblem::abilities(&ability.spec).is_some()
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
            harmonize_cost,
            mayhem,
            freerunning_cost,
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
            loyalty: parse_number(face.loyalty.as_deref())?,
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

    fn add_abilities<'a>(
        &mut self,
        abilities: impl Iterator<Item = &'a CompiledAbility> + Clone,
        owner: AbilityOwner,
        source_name: &str,
        defer_linked: bool,
    ) -> Result<Vec<AbilityDefId>, CatalogError> {
        if defer_linked {
            self.deferred_linked_abilities.extend(
                abilities
                    .clone()
                    .filter(|ability| is_linked_companion(ability))
                    .cloned()
                    .map(|ability| (ability, owner, source_name.to_owned())),
            );
        }
        let definitions = abilities
            .filter(|ability| !defer_linked || !is_linked_companion(ability))
            .map(|ability| {
                let bound = crate::compiler_draw_life::registered_ability(
                    ability,
                    self.catalog.registries(),
                )?;
                let entry_bound = crate::compiler_entry_counter_quantity::registered_ability(
                    bound.as_ref(),
                    self.catalog.registries(),
                )?;
                let ability = entry_bound.as_ref();
                let id: AbilityDefId = dense_id(self.catalog.ability_count())?;
                let program: ProgramId = dense_id(self.catalog.program_count())?;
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
                let condition_program = ability
                    .condition_program
                    .as_ref()
                    .map(|condition| {
                        let id: ProgramId = dense_id(
                            self.condition_program_start + self.deferred_condition_programs.len(),
                        )?;
                        self.deferred_condition_programs.push(condition.clone());
                        Ok(id)
                    })
                    .transpose()?;
                let activation_cost = ability
                    .spec
                    .activation
                    .as_ref()
                    .and_then(|activation| activation.mana_cost.as_ref())
                    .map(|mana_cost| {
                        let id: CostExprId = dense_id(self.catalog.cost_count())?;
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
                        let id: CostExprId = dense_id(self.catalog.cost_count())?;
                        self.catalog.push_cost(increase.cost.clone());
                        Ok(id)
                    })
                    .transpose()?;
                let continuous_programs = ability
                    .continuous_programs
                    .iter()
                    .map(|continuous| {
                        let id: ProgramId = dense_id(
                            self.continuous_program_start + self.deferred_continuous_programs.len(),
                        )?;
                        self.deferred_continuous_programs.push(continuous.clone());
                        Ok(id)
                    })
                    .collect::<Result<Vec<_>, CatalogError>>()?;
                let mut shape = ability_shape_from_spec(
                    &ability.spec,
                    PrimaryProgramIds {
                        resolution: program,
                        condition: condition_program,
                        payment_preparation: payment_preparation_program,
                        payment_alternate: payment_alternate_program,
                    },
                    activation_cost,
                    resolution_payment_cost,
                    target_count_cost_increase,
                    &continuous_programs,
                    self.catalog.registries(),
                )?;
                crate::compiler::keyword_procedures::register_capture(
                    &mut self.catalog,
                    &ability.spec,
                    &mut shape.trigger,
                )?;
                if matches!(
                    ability.mechanic_id.as_str(),
                    "attachment.reconfigure_attach" | "attachment.reconfigure_detach"
                ) {
                    shape.traits.remove(&AbilityTrait::Equip);
                    shape.traits.insert(AbilityTrait::Reconfigure);
                }
                shape
                    .traits
                    .extend(card_name_self_reference_trait(ability, source_name));
                if ability.solved {
                    shape.traits.insert(AbilityTrait::Solved);
                }
                if let Some(level) = ability.class_level {
                    shape.traits.insert(AbilityTrait::ClassLevel(level));
                }
                if let Some((minimum, maximum)) = ability.level_range {
                    shape
                        .traits
                        .insert(AbilityTrait::LevelRange { minimum, maximum });
                }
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
                    resolution_payment: shape.resolution_payment.map(Box::new),
                    resolution_sacrifice: shape.resolution_sacrifice.map(Box::new),
                    resolution_object_choice: shape.resolution_object_choice.map(Box::new),
                    resolution_number_choice: crate::compiler_resolution_number::choice(
                        &ability.spec,
                    )
                    .map(Box::new),
                    resolution_objects: shape.resolution_objects,
                    resolution_subgame: crate::compiler_subgame::definition(&ability.spec),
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
                    named_conjure_definition: crate::compiler_named_conjure::name(&ability.spec)
                        .map(|name| {
                            self.conjure_definitions
                                .get(name)
                                .copied()
                                .ok_or(CatalogError::InvalidReference)
                        })
                        .transpose()?,
                    token_definitions: ability
                        .spec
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
                };
                self.record_ability(
                    ability,
                    definition,
                    PrimaryProgramIds {
                        resolution: program,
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
    ) -> Result<(), CatalogError> {
        for (index, key) in tokens.keys().enumerate() {
            self.token_ids
                .insert(key.clone(), dense_id(self.catalog.token_count() + index)?);
        }
        for compiled in tokens.values() {
            let token = &compiled.spec;
            let id: TokenDefId = dense_id(self.catalog.token_count())?;
            let mana_cost: CostExprId = dense_id(self.catalog.cost_count())?;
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
                power: is_creature.then_some(NumberExpr::Constant(token.power)),
                toughness: is_creature.then_some(NumberExpr::Constant(token.toughness)),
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
                let id: ComponentDefId = dense_id(self.catalog.component_count())?;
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
            .map(|ability| {
                ability.continuous_programs.len()
                    + ability
                        .modes
                        .iter()
                        .map(|mode| mode.continuous_programs.len())
                        .sum::<usize>()
            })
            .sum::<usize>()
        + abilities
            .filter(|ability| is_linked_companion(ability))
            .map(ability_program_count)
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

fn ability_program_count(ability: &CompiledAbility) -> usize {
    1 + ability
        .modes
        .iter()
        .enumerate()
        .filter(|(index, mode)| *index != 0 || mode.program != ability.program)
        .count()
        + usize::from(ability.payment_preparation_program.is_some())
        + usize::from(ability.payment_alternate_program.is_some())
}

fn is_linked_companion(ability: &CompiledAbility) -> bool {
    ability
        .link
        .is_some_and(|link| link.role == AbilityLinkRole::Pair)
}

fn dense_id<K>(length: usize) -> Result<DenseId<K>, CatalogError> {
    u32::try_from(length)
        .map(DenseId::from_index)
        .map_err(|_| CatalogError::Capacity)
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
    let mut mechanics = BTreeSet::new();
    let mut card_names = BTreeSet::new();
    for card in cards {
        card_names.insert(card.card.name.clone());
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
            if let Some(cleave) = ability
                .spec
                .mode_choice
                .as_ref()
                .and_then(|choice| choice.extension.cleave.as_ref())
            {
                mechanics.insert(cleave.mechanic.clone());
            }
            if ability
                .spec
                .changes_text_words(TextWordDomain::BasicLandType)
            {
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
            card_names.extend(
                ability
                    .spec
                    .referenced_tokens()
                    .map(|token| token.name.clone()),
            );
            keywords.extend(
                ability
                    .spec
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
            subtypes.extend(ability.spec.referenced_subtypes().map(str::to_owned));
            if let Some(subtype) = crate::compiler_draw_life::subtype(&ability.spec) {
                subtypes.insert(subtype.to_owned());
            }
            supertypes.extend(ability.spec.referenced_supertypes().map(str::to_owned));
        }
        for face in &card.card.faces {
            crate::compiler_splice::collect(
                &face.splice,
                &mut card_types,
                &mut subtypes,
                &mut supertypes,
            );
            crate::compiler_suspend::collect_keywords(face.suspend.as_ref(), &mut keywords);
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
    condition: Option<ProgramId>,
    payment_preparation: Option<ProgramId>,
    payment_alternate: Option<ProgramId>,
}

fn trigger_definition(
    spec: &AbilitySpec,
    condition_program: Option<ProgramId>,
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
                    .map(|predicate| target_predicate(registries, predicate))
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
                captures: trigger_captures::for_spec(spec, trigger),
            })
        })
        .transpose()
}

fn is_rampage_spec(spec: &AbilitySpec) -> bool {
    spec.kind == AbilityKind::Triggered
        && spec.trigger.as_ref().is_some_and(|trigger| {
            trigger.event == crate::TriggerEventKind::BecomesBlocked
                && trigger.subject == crate::TriggerSubject::Source
        })
        && matches!(
            spec.effects.as_slice(),
            [EffectSpec::CombatCountPowerToughness {
                power: NumberExpr::Constant(power),
                toughness: NumberExpr::Constant(toughness),
                count: crate::CombatCountSpec::BlockersBeyondFirst,
                recipient: crate::EffectRecipient::Source,
            }] if power == toughness && *power > 0
        )
}

fn ability_shape_from_spec(
    spec: &AbilitySpec,
    programs: PrimaryProgramIds,
    activation_cost: Option<super::CostExprId>,
    resolution_payment_cost: Option<ResolutionPaymentCost>,
    target_count_cost: Option<super::CostExprId>,
    continuous_programs: &[ProgramId],
    registries: &SemanticRegistries,
) -> Result<AbilityShape, CatalogError> {
    let activation = activation_definition(spec.activation.as_ref(), activation_cost, registries)?;
    let additional_costs = additional_cost_definitions(spec, registries)?;
    let target_count_cost_increase = spec.target_count_cost_increase.as_ref().map(|increase| {
        TargetCountCostIncreaseDefinition {
            free_targets: increase.free_targets,
            cost: target_count_cost.expect("target-count cost was built"),
        }
    });
    let trigger = trigger_definition(spec, programs.condition, registries)?;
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
    let targets = target_groups(registries, &spec.targets)?;
    let static_contributions =
        static_contributions(spec, programs.resolution, continuous_programs, registries)?;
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
            && spec.effects.iter().any(|effect| {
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
            })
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
    if spec.uses_attached_object() {
        traits.insert(AbilityTrait::UsesAttachedObject);
    }
    if matches!(
        spec.targets.as_slice(),
        [target] if target.count_binding == crate::TargetCountBinding::ExactlyChosenX
    ) {
        traits.insert(AbilityTrait::TargetsEqualChosenX);
    }
    match spec.variable_definition {
        Some(crate::VariableDefinition::OpponentGraveyardArtifactOrCreatureCards) => {
            traits.insert(AbilityTrait::ChosenXEqualsOpponentGraveyardArtifactOrCreatureCount);
        }
        None => {}
    }
    if spec.effects.iter().any(|effect| {
        matches!(
            effect,
            EffectSpec::Primitive(crate::EffectPrimitive::DistributeCounters {
                amount: NumberExpr::Variable(NumberVariable::ChosenX),
                ..
            })
        )
    }) {
        traits.insert(AbilityTrait::DistributesChosenXAmongTargets);
    }
    if spec.effects.as_slice() == [EffectSpec::AttachTargetToTarget] && spec.targets.len() == 2 {
        traits.insert(AbilityTrait::AttachesTargetToTarget);
    }
    if crate::compiler_equip::is_equip_spec(spec) {
        traits.insert(AbilityTrait::Equip);
    }
    if has_optional_resolution(spec) {
        traits.insert(AbilityTrait::OptionalResolution);
    }
    if spec
        .mode_choice
        .as_ref()
        .is_some_and(|choice| choice.extension.choose_on_resolution)
    {
        traits.insert(AbilityTrait::ChooseModesOnResolution);
    }
    if is_rampage_spec(spec) {
        traits.insert(AbilityTrait::Rampage);
    }
    if spec.trigger.as_ref().is_some_and(|trigger| {
        matches!(
            trigger.observation_condition,
            Some(crate::TriggerObservationCondition::OnceEachTurn(_))
        )
    }) {
        traits.insert(AbilityTrait::TriggerOnceEachTurn);
    }
    let programs = match spec.kind {
        AbilityKind::Static if spec.effects.iter().any(entry::is_entry_replacement) => {
            AbilityPrograms {
                replacement: Some(programs.resolution),
                ..AbilityPrograms::default()
            }
        }
        AbilityKind::Static => AbilityPrograms {
            continuous: vec![programs.resolution],
            ..AbilityPrograms::default()
        },
        AbilityKind::Spell | AbilityKind::Activated | AbilityKind::Triggered => AbilityPrograms {
            condition: programs.condition,
            resolution: Some(programs.resolution),
            ..AbilityPrograms::default()
        },
    };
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
            })
        })
        .transpose()
}

include!("catalog_builder_trigger_condition.rs");
include!("catalog_builder_static_selector.rs");

include!("catalog_builder_mana_kind.rs");

#[path = "catalog_builder_syntax.rs"]
mod syntax;
