use std::collections::{BTreeMap, BTreeSet};

use vizier_rules::{Capability, Ruleset, RulesetError, SemanticDescriptor, SemanticNamespace};

use crate::{CompiledCard, TextWordDomain};

// A counter can grant a keyword even when no card in the pack prints it (122.1b).
// A caller linking against a frozen ruleset can only use its declared vocabulary.
// Printed and program requirements are collected separately and remain mandatory.
pub(super) fn collect_counter_keywords(
    cards: &[CompiledCard],
    keywords: &mut BTreeSet<String>,
    frozen: Option<&Ruleset>,
) {
    if cards.is_empty() {
        return;
    }
    for &(_, keyword) in vizier_content_magic::GrantedKeyword::COUNTERS {
        let name = keyword.oracle_name();
        if frozen.is_none_or(|rules| {
            rules
                .semantic(SemanticNamespace::KeywordAbility, name)
                .is_some()
        }) {
            keywords.insert(name.to_owned());
        }
    }
}

/// Extends a frozen engine ruleset with the semantic vocabulary required by
/// compiled cards, then freezes a new content-addressed ruleset.
///
/// # Errors
///
/// Returns a typed conflict, capacity, dependency, or registry error.
pub fn ruleset_for_cards(base: &Ruleset, cards: &[CompiledCard]) -> Result<Ruleset, RulesetError> {
    let mut names = SemanticNames::default();
    collect_counter_keywords(cards, &mut names.keywords, None);
    for card in cards {
        names.card_names.insert(card.card.name.clone());
        names
            .card_names
            .extend(card.selection_names.iter().cloned());
        names.keywords.extend(card.card.keywords.iter().cloned());
        crate::token_vocabulary::extend(
            &card.tokens,
            &mut names.card_names,
            &mut names.card_types,
            &mut names.subtypes,
            &mut names.keywords,
            &mut names.supertypes,
        );
        if card
            .card
            .keywords
            .iter()
            .any(|keyword| keyword == "Changeling")
        {
            names.subtypes.extend(
                vizier_content_magic::CREATURE_SUBTYPES
                    .lines()
                    .map(str::to_owned),
            );
        }
        for ability in card.all_abilities() {
            names.collect_ability(ability);
        }
        for face in &card.card.faces {
            // Bestow adds the Aura subtype only while bestowed (702.103).
            if face.bestow_cost.is_some() {
                names.subtypes.insert("Aura".to_owned());
            }
            crate::compiler_splice::collect(
                &face.splice,
                &mut names.card_types,
                &mut names.subtypes,
                &mut names.supertypes,
            );
            crate::compiler_suspend::collect_keywords(face.suspend.as_ref(), &mut names.keywords);
            crate::compiler_buyback::collect_costs(
                &face.kicker_additional_costs,
                &mut names.card_types,
                &mut names.subtypes,
                &mut names.supertypes,
            );
            crate::compiler_buyback::collect_costs(
                &face.flashback_additional_costs,
                &mut names.card_types,
                &mut names.subtypes,
                &mut names.supertypes,
            );
            crate::compiler_buyback::collect_costs(
                &face.freerunning_additional_costs,
                &mut names.card_types,
                &mut names.subtypes,
                &mut names.supertypes,
            );
            crate::compiler_buyback::collect(
                face.buyback.as_ref(),
                &mut names.card_types,
                &mut names.subtypes,
                &mut names.supertypes,
            );
            names.card_names.insert(face.name.clone());
            names
                .supertypes
                .extend(face.type_line.supertypes.iter().cloned());
            names
                .card_types
                .extend(face.type_line.card_types.iter().cloned());
            names
                .subtypes
                .extend(face.type_line.subtypes.iter().cloned());
        }
        names.card_names.extend(
            card.card
                .components
                .iter()
                .map(|component| component.name.clone()),
        );
    }

    let mut builder = None;
    if cards
        .iter()
        .any(|card| card.card.faces.iter().any(|face| face.mutate.is_some()))
    {
        let capability = Capability::CoreAction(vizier_rules::ActionKind::MergeMutatingSpell);
        if !base.capabilities().contains(&capability) {
            builder
                .get_or_insert_with(|| base.to_builder())
                .provide_capability(capability);
        }
    }
    for capability in cards
        .iter()
        .flat_map(CompiledCard::all_abilities)
        .flat_map(crate::compiled_ability_capabilities::required_capabilities)
        .chain(
            cards
                .iter()
                .flat_map(crate::compiler_awaken::required_capabilities),
        )
        .chain(
            cards
                .iter()
                .flat_map(crate::compiler_initiative::required_capabilities),
        )
        .chain(
            cards
                .iter()
                .flat_map(crate::compiler_speed::required_capabilities),
        )
        .chain(
            cards
                .iter()
                .flat_map(crate::compiler_ascend::required_capabilities),
        )
    {
        if !base.capabilities().contains(&capability) {
            builder
                .get_or_insert_with(|| base.to_builder())
                .provide_capability(capability);
        }
    }
    for (namespace, external_id, required_capabilities) in names.entries() {
        let descriptor = SemanticDescriptor {
            namespace,
            content_hash: vizier_content_magic::semantic_descriptor_hash(namespace, &external_id),
            external_id,
            schema_version: 1,
            required_capabilities,
        };
        if let Some(existing) = base.semantic(namespace, &descriptor.external_id) {
            if existing == &descriptor {
                continue;
            }
            // A mechanic the base already names is described by the union of the
            // capabilities its abilities require over the cards it was derived
            // from; adding cards widens that union, as deriving the ruleset from
            // all the cards at once would. Any other difference is a conflict.
            if namespace == SemanticNamespace::Mechanic {
                if existing.schema_version == descriptor.schema_version
                    && existing.content_hash == descriptor.content_hash
                    && descriptor
                        .required_capabilities
                        .is_subset(&existing.required_capabilities)
                {
                    continue;
                }
                builder
                    .get_or_insert_with(|| base.to_builder())
                    .extend_semantic(descriptor)?;
                continue;
            }
            return Err(RulesetError::ConflictingSemantic {
                namespace,
                external_id: descriptor.external_id,
            });
        }
        builder
            .get_or_insert_with(|| base.to_builder())
            .register_semantic(descriptor)?;
    }
    builder.map_or_else(|| Ok(base.clone()), vizier_rules::RulesetBuilder::freeze)
}

#[derive(Default)]
struct SemanticNames {
    supertypes: BTreeSet<String>,
    card_types: BTreeSet<String>,
    subtypes: BTreeSet<String>,
    keywords: BTreeSet<String>,
    mechanics: BTreeMap<String, BTreeSet<Capability>>,
    card_names: BTreeSet<String>,
}

impl SemanticNames {
    fn collect_ability(&mut self, ability: &crate::CompiledAbility) {
        self.subtypes.extend(ability.entry_subtype.iter().cloned());
        if let Ok(Some(steps)) = vizier_content_magic::decode_entry_program(&ability.program) {
            self.subtypes
                .extend(steps.subtype_names().into_iter().map(str::to_owned));
        }
        if let Ok(vizier_content_magic::StaticOperation::EntersAsCopy { pool, .. }) =
            vizier_content_magic::decode_static_operation(&ability.program)
        {
            self.subtypes
                .extend(pool.subtype_names().into_iter().map(str::to_owned));
        }
        if let Ok(Some(choice)) =
            vizier_content_magic::decode_entry_characteristics(&ability.program)
        {
            self.subtypes.extend(
                choice
                    .options
                    .into_iter()
                    .filter_map(|option| option.add_subtype),
            );
        }
        match ability.mechanic_id.as_str() {
            "keyword.increment" => {
                self.keywords.insert("Increment".to_owned());
            }
            // A counter can grant exalted even when no face prints it.
            "keyword.exalted" => {
                self.keywords.insert("Exalted".to_owned());
            }
            "keyword.extort" => {
                self.keywords.insert("Extort".to_owned());
            }
            "keyword.prowess" => {
                self.keywords.insert("Prowess".to_owned());
            }
            _ => {}
        }
        self.subtypes.extend(
            ability
                .display
                .iter()
                .flat_map(crate::catalog_builder::display::subtypes)
                .map(str::to_owned),
        );
        if ability.program.operations.iter().any(|operation| {
            matches!(
                operation,
                vizier_rules::Operation::ConstEntryValueDomain {
                    value: vizier_rules::EntryValueKind::CreatureType,
                    ..
                } | vizier_rules::Operation::Select {
                    // A shared domain can precede a loop over players. All
                    // legal types are available, even in an empty game.
                    selector: vizier_rules::SelectorKind::CreatureTypeOptions,
                    ..
                } | vizier_rules::Operation::Choose {
                    kind: vizier_rules::DecisionKind::CreatureType,
                    ..
                }
            )
        }) || ability.spec.effects.iter().any(|effect| {
            matches!(
                effect,
                crate::EffectSpec::ScalarValueChoice(crate::ability_spec::ValueChoiceSpec {
                    domain: vizier_rules::ScalarChoiceKind::CreatureType,
                    ..
                })
            ) || matches!(effect,
        crate::EffectSpec::EntersChooseValues { choices: crate::ability_spec::EntryChoiceSpec::Values(choices) }
            if choices.iter().any(|choice| choice.quality() == crate::EntryValueKind::CreatureType))
        }) {
            self.subtypes
                .extend(vizier_content_magic::CREATURE_SUBTYPES.lines().map(str::to_owned));
        }

        if ability.changes_text_words(TextWordDomain::BasicLandType) {
            self.subtypes
                .extend(["Plains", "Island", "Swamp", "Mountain", "Forest"].map(str::to_owned));
            self.keywords.extend(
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
        self.card_names
            .extend(ability.referenced_tokens().map(|token| token.name.clone()));
        self.card_names
            .extend(ability.spec.referenced_card_names().map(str::to_owned));
        self.keywords.extend(
            ability
                .referenced_keywords()
                .map(|keyword| keyword.oracle_name().to_owned()),
        );
        self.card_types.extend(
            ability
                .spec
                .referenced_permanent_types()
                .map(|value| value.oracle_name().to_owned()),
        );
        self.card_types
            .extend(ability.spec.referenced_card_type_names().map(str::to_owned));
        let (characteristic_types, characteristic_subtypes, spell_types) =
            ability.node_characteristic_vocabulary();
        self.card_types.extend(
            characteristic_types
                .into_iter()
                .map(|kind| kind.oracle_name().to_owned()),
        );
        self.card_types
            .extend(spell_types.into_iter().map(str::to_owned));
        self.subtypes.extend(characteristic_subtypes);
        if let Some(selector) = &ability.static_selector {
            self.card_types.extend(
                selector
                    .permanent_types
                    .iter()
                    .chain(&selector.excluded_permanent_types)
                    .map(|kind| kind.oracle_name().to_owned()),
            );
            self.subtypes.extend(selector.subtypes.iter().cloned());
            self.subtypes.extend(
                selector
                    .predicate
                    .iter()
                    .flat_map(|predicate| predicate.subtypes())
                    .map(str::to_owned),
            );
            self.supertypes
                .extend(selector.supertype.map(|kind| kind.oracle_name().to_owned()));
        }
        if let Some(condition) = &ability.static_condition {
            self.card_types.extend(
                condition
                    .graveyard_card_types()
                    .iter()
                    .map(|ty| ty.oracle_name().to_owned()),
            );
            self.card_types.extend(
                crate::ability_references::condition_permanent_types(condition)
                    .into_iter()
                    .map(|kind| kind.oracle_name().to_owned()),
            );
            self.subtypes.extend(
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
                self.supertypes.insert("Snow".to_owned());
            }
        }
        if ability.needs_implicit_creature_type() {
            self.card_types.insert("Creature".to_owned());
        }
        // A card that gains suspend gets haste as it is cast (702.62a).
        if ability.mechanic_id == "internal.gained_suspend" {
            self.keywords.insert("Haste".to_owned());
        }
        self.subtypes
            .extend(ability.referenced_subtypes().map(str::to_owned));
        self.supertypes
            .extend(ability.spec.referenced_supertypes().map(str::to_owned));
        self.supertypes
            .extend(ability.node_constant_supertypes().map(str::to_owned));
        if let Some(cleave) = ability
            .spec
            .mode_choice
            .as_ref()
            .and_then(|choice| choice.extension.cleave.as_ref())
        {
            self.mechanics
                .entry(cleave.mechanic.clone())
                .or_default()
                .extend(
                    ability
                        .modes
                        .iter()
                        .skip(1)
                        .flat_map(|mode| mode.program.required_capabilities.iter().copied()),
                );
        }
        self.mechanics
            .entry(ability.mechanic_id.clone())
            .or_default()
            .extend(ability.program.required_capabilities.iter().copied());
    }

    fn entries(self) -> impl Iterator<Item = (SemanticNamespace, String, BTreeSet<Capability>)> {
        let empty = |namespace, values: BTreeSet<String>| {
            values
                .into_iter()
                .map(move |value| (namespace, value, BTreeSet::new()))
        };
        empty(SemanticNamespace::Supertype, self.supertypes)
            .chain(empty(SemanticNamespace::CardType, self.card_types))
            .chain(empty(SemanticNamespace::Subtype, self.subtypes))
            .chain(empty(SemanticNamespace::KeywordAbility, self.keywords))
            .chain(
                self.mechanics.into_iter().map(|(value, capabilities)| {
                    (SemanticNamespace::Mechanic, value, capabilities)
                }),
            )
            .chain(empty(SemanticNamespace::CardName, self.card_names))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::default_ruleset;

    const BEAR: &str = r#"{"oracle_id":"00000000-0000-0000-0000-000000000040","name":"Any Bear","layout":"normal","type_line":"Creature — Bear","power":"2","toughness":"2"}"#;

    #[test]
    fn semantic_ids_are_frozen_by_ruleset_not_input_order() {
        let base = default_ruleset().expect("base ruleset");
        let bear = crate::compile_oracle_fixture(BEAR, &base).expect("bear");
        let first = ruleset_for_cards(&base, std::slice::from_ref(&bear)).expect("first");
        let second = ruleset_for_cards(&base, std::slice::from_ref(&bear)).expect("second");
        let unchanged = ruleset_for_cards(&first, &[bear]).expect("unchanged extension");
        assert_eq!(unchanged, first.to_builder().freeze().unwrap());
        assert_eq!(unchanged.semantics().as_ptr(), first.semantics().as_ptr());

        assert_eq!(first.hash(), second.hash());
        assert!(first.semantic(SemanticNamespace::Subtype, "Bear").is_some());

        crate::compiled_ability_capabilities_tests::
            assert_modal_program_capabilities_extend_ruleset();
    }
}
