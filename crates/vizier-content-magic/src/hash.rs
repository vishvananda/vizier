#[path = "hash_resolution_payment.rs"]
mod resolution_payment;
use resolution_payment::hash_resolution_payment;
#[path = "hash_reflexive_payment.rs"]
mod reflexive_payment;
#[path = "hash_trigger_capture.rs"]
mod trigger_capture;
#[path = "hash_trigger_condition.rs"]
mod trigger_condition;
use trigger_condition::hash_trigger_condition;
#[path = "hash_components.rs"]
mod components;
use components::{hash_components, hash_printings};
#[path = "hash_class.rs"]
mod class;
#[path = "hash_keyword_alternatives.rs"]
mod keyword_alternatives;
#[path = "hash_resolution_sacrifice.rs"]
mod resolution_sacrifice;
use crate::{
    AbilityKind, AbilityLinkRole, AbilityTrait, AbilityZone, ComponentKind, DefinitionCatalog,
    Layout, ManaColor, ManaKind, ManaSymbol, NumberExpr, NumberVariable, TargetPredicate,
    TriggerControllerScope,
};
use vizier_core::{CanonicalHasher, Hash256};
use vizier_rules::{Capability, Operation, Program};
#[path = "hash_face_costs.rs"]
mod face_costs;
#[path = "hash_length.rs"]
mod length;
#[path = "hash_mana_spend_restriction.rs"]
mod mana_spend_restriction;
#[path = "hash_permanent_condition.rs"]
mod permanent_condition;
#[path = "hash_program.rs"]
pub(crate) mod program;
#[path = "hash_strings.rs"]
mod strings;
#[path = "hash_target_predicate.rs"]
mod target_predicate;
#[path = "hash_trigger_observation.rs"]
mod trigger_observation;
#[path = "hash_trigger_rule.rs"]
mod trigger_rule;
#[path = "hash_trigger_subject.rs"]
mod trigger_subject;
#[path = "hash_zone_characteristics.rs"]
mod zone_characteristics;
use length::hash_len;
#[path = "hash_activation_conditions.rs"]
mod activation_conditions;
#[path = "hash_additional_costs.rs"]
mod additional_costs;
use activation_conditions::hash_activation_conditions;
#[path = "hash_target_tapped.rs"]
mod target_tapped;
use program::{hash_capture_kind, hash_number, hash_programs, hash_value_type};
use strings::{hash_option_string, hash_strings};
#[cfg(test)]
#[path = "hash_tests.rs"]
mod tests;
impl DefinitionCatalog {
    #[must_use]
    pub fn canonical_hash(&self) -> Hash256 {
        self.hash_cache.get_or_compute(self)
    }
    pub(crate) fn compute_canonical_hash(&self) -> Hash256 {
        let mut hash = if self.has_dense_tables() {
            CanonicalHasher::new(b"vizier-definition-catalog-v2")
        } else {
            let mut hash = CanonicalHasher::new(b"vizier-sparse-definition-catalog-v1");
            for indices in [
                self.cards.indices(),
                self.faces.indices(),
                self.abilities.indices(),
                self.tokens.indices(),
                self.costs.indices(),
                self.programs.indices(),
                self.components.indices(),
                self.printings.indices(),
            ] {
                hash_len(&mut hash, indices.len());
                for index in indices {
                    hash.u64(u64::try_from(index).expect("catalog index fits u64"));
                }
            }
            hash
        };
        hash_registries(&mut hash, self);
        hash_cards(&mut hash, self);
        hash_faces(&mut hash, self);
        hash_costs(&mut hash, self);
        hash_abilities(&mut hash, self);
        hash_tokens(&mut hash, self);
        hash_programs(&mut hash, &self.programs);
        hash_components(&mut hash, self);
        hash_printings(&mut hash, self);
        crate::dungeon_catalog::hash(&mut hash, self);
        hash.finish()
    }
    #[must_use]
    pub fn registry_hash(&self) -> Hash256 {
        let mut hash = CanonicalHasher::new(b"vizier-semantic-registries-v1");
        hash_registries(&mut hash, self);
        hash.finish()
    }
    #[must_use]
    pub fn required_capabilities(&self) -> std::collections::BTreeSet<Capability> {
        self.programs
            .iter()
            .flat_map(|program| program.required_capabilities.iter().copied())
            .chain(
                self.abilities
                    .iter()
                    .filter_map(|ability| ability.resolution_subgame.map(|_| Capability::Subgames)),
            )
            .chain(self.faces.iter().filter_map(|face| {
                face.mutate
                    .map(|_| Capability::CoreAction(vizier_rules::ActionKind::MergeMutatingSpell))
            }))
            .collect()
    }
}
#[path = "hash_splice.rs"]
mod splice;

fn hash_ability_link_role(hash: &mut CanonicalHasher, role: AbilityLinkRole) {
    match role {
        AbilityLinkRole::Exiler => hash.tag(1),
        AbilityLinkRole::LinkedReference => hash.tag(2),
        AbilityLinkRole::Imprint => hash.tag(3),
        AbilityLinkRole::Pair => hash.tag(4),
        AbilityLinkRole::Custom(tag) => {
            hash.tag(5);
            hash.u32(u32::from(tag));
        }
    }
}
fn hash_registries(hash: &mut CanonicalHasher, catalog: &DefinitionCatalog) {
    for entries in [
        catalog.registries.supertypes.entries(),
        catalog.registries.card_types.entries(),
        catalog.registries.subtypes.entries(),
        catalog.registries.keywords.entries(),
        catalog.registries.mechanics.entries(),
        catalog.registries.card_names.entries(),
    ] {
        hash_len(hash, entries.len());
        for entry in entries {
            hash.bytes(entry.external_id.as_bytes());
            hash.u32(entry.schema_version);
        }
    }
}
fn hash_cards(hash: &mut CanonicalHasher, catalog: &DefinitionCatalog) {
    hash_len(hash, catalog.cards.len());
    for card in &catalog.cards {
        hash.u32(card.id.index());
        hash.bytes(card.oracle_id.as_bytes());
        if let Some(local) = &card.local_id {
            hash.bytes(b"vizier-local-card-v1");
            hash.bytes(local.namespace.as_bytes());
            hash.bytes(local.card.as_bytes());
            hash.u32(local.revision);
        }
        hash_len(hash, card.original_set_codes.len());
        for code in &card.original_set_codes {
            hash.u64(code.raw());
        }
        hash.u32(card.name.index());
        hash_layout(hash, card.layout);
        hash_dense_ids(hash, &card.faces);
        hash.u32(card.default_face.index());
        hash.tag(card.color_identity.bits());
        hash.bool(card.color_identity_is_explicit);
        hash_option_mana_kinds(hash, card.produced_mana.as_deref());
        hash_dense_ids(hash, &card.components);
        hash.u32(card.printing.index());
        hash_dense_ids(hash, &card.keywords);
        hash_len(hash, card.deck_restrictions.len());
        for restriction in &card.deck_restrictions {
            hash.tag(match restriction {
                crate::CardDeckRestriction::RequiresAnte => 1,
                crate::CardDeckRestriction::CanBeCommander => 2,
                crate::CardDeckRestriction::UnlimitedCopies => 3,
                crate::CardDeckRestriction::Partner(crate::PartnerAbility::Partner) => 4,
                crate::CardDeckRestriction::Partner(crate::PartnerAbility::CharacterSelect) => 5,
                crate::CardDeckRestriction::Partner(crate::PartnerAbility::FatherAndSon) => 6,
                crate::CardDeckRestriction::Partner(crate::PartnerAbility::FriendsForever) => 7,
                crate::CardDeckRestriction::Partner(crate::PartnerAbility::Survivors) => 8,
                crate::CardDeckRestriction::Partner(crate::PartnerAbility::With(_)) => 9,
                crate::CardDeckRestriction::Partner(crate::PartnerAbility::ChooseBackground) => 10,
                crate::CardDeckRestriction::Partner(crate::PartnerAbility::DoctorsCompanion) => 11,
                crate::CardDeckRestriction::CommanderPair(_) => 12,
                crate::CardDeckRestriction::CommanderDeck(_) => 13,
                crate::CardDeckRestriction::CopyLimit(_) => 14,
                crate::CardDeckRestriction::AttractionLights(_) => 15,
            });
            if let crate::CardDeckRestriction::AttractionLights(lights) = restriction {
                hash.tag(*lights);
            }
            if let crate::CardDeckRestriction::CopyLimit(limit) = restriction {
                hash.tag(*limit);
            }
            if let crate::CardDeckRestriction::CommanderPair(pairing) = restriction {
                hash.tag(pairing.code());
            }
            if let crate::CardDeckRestriction::CommanderDeck(allowance) = restriction {
                hash.tag(allowance.code());
            }
            if let crate::CardDeckRestriction::Partner(crate::PartnerAbility::With(name)) =
                restriction
            {
                hash.u32(name.index());
            }
        }
        hash_len(hash, card.casting_restrictions.len());
        for restriction in &card.casting_restrictions {
            hash.tag(match restriction {
                crate::CardCastingRestriction::DeclareBlockersStep => 2,
                crate::CardCastingRestriction::CombatBeforeBlockers => 3,
                crate::CardCastingRestriction::BeforeCombatDamage => 4,
                crate::CardCastingRestriction::NoPermanentNamedOnBattlefield => 9,
                crate::CardCastingRestriction::NoUntappedPermanentTargets => 12,
                crate::CardCastingRestriction::NoUntappedCreatureTargets => 13,
                crate::CardCastingRestriction::FlashIfTargetsControlledPermanent => 14,
            });
        }
    }
}
fn hash_faces(hash: &mut CanonicalHasher, catalog: &DefinitionCatalog) {
    hash_len(hash, catalog.faces.len());
    for face in &catalog.faces {
        hash.u32(face.id.index());
        hash.u32(face.card.index());
        hash_option_string(hash, face.oracle_id.as_deref());
        hash.u32(face.name.index());
        hash.u32(face.mana_cost.index());
        if let Some(gift) = face.gift {
            hash.tag(0xBC);
            hash.tag(gift.tag());
        }
        if let Some(cost) = face.kicker_cost {
            hash.bool(true);
            hash.u32(cost.mana_cost.index());
            if cost.repeatable {
                hash.tag(0xBD);
            }
            if let Some(second) = cost.second {
                hash.tag(0xC0);
                hash.u32(second.index());
            }
            if !face.kicker_additional_costs.is_empty() {
                hash.tag(0xBE);
                additional_costs::hash(hash, &face.kicker_additional_costs);
            }
        }
        if let Some(buyback) = &face.buyback {
            hash.tag(0xBB);
            hash.u32(buyback.mana_cost.index());
            additional_costs::hash(hash, &buyback.additional_costs);
        }
        hash.tag(face.colors.bits());
        hash.bool(face.colors_are_explicit);
        match face.color_indicator {
            Some(colors) => {
                hash.bool(true);
                hash.tag(colors.bits());
            }
            None => hash.bool(false),
        }
        hash_option_mana_kinds(hash, face.produced_mana.as_deref());
        hash_dense_ids(hash, &face.type_line.supertypes);
        hash_dense_ids(hash, &face.type_line.card_types);
        hash_dense_ids(hash, &face.type_line.subtypes);
        for number in [&face.power, &face.toughness, &face.loyalty, &face.defense] {
            hash_number(hash, number.as_ref());
        }
        hash_dense_ids(hash, &face.abilities);
        if !face.keyword_ordinals.is_empty() {
            hash.bytes(b"face.keyword_ordinals");
            hash_len(hash, face.keyword_ordinals.len());
            for ordinal in &face.keyword_ordinals {
                hash.u32(*ordinal);
            }
        }
        if catalog.card(face.card).is_some_and(|card| {
            matches!(
                card.layout,
                crate::Layout::Transform | crate::Layout::ModalDfc
            )
        }) {
            hash_dense_ids(hash, &face.keywords);
        }
        face_costs::hash(hash, face);
    }
}
fn hash_costs(hash: &mut CanonicalHasher, catalog: &DefinitionCatalog) {
    hash_len(hash, catalog.costs.len());
    for cost in &catalog.costs {
        hash_mana_cost(hash, cost);
    }
}
fn hash_mana_cost(hash: &mut CanonicalHasher, cost: &crate::ManaCostExpr) {
    hash_len(hash, cost.symbols.len());
    for symbol in &cost.symbols {
        match symbol {
            ManaSymbol::Generic(value) => {
                hash.tag(1);
                hash.u32(*value);
            }
            ManaSymbol::Kind(kind) => {
                hash.tag(2);
                hash_mana_kind(hash, *kind);
            }
            ManaSymbol::Variable => hash.tag(3),
            ManaSymbol::Snow => hash.tag(4),
            ManaSymbol::Hybrid(left, right) => {
                hash.tag(5);
                hash_mana_kind(hash, *left);
                hash_mana_kind(hash, *right);
            }
            ManaSymbol::Phyrexian(kind) => {
                hash.tag(6);
                hash_mana_kind(hash, *kind);
            }
            ManaSymbol::GenericHybrid(value, kind) => {
                hash.tag(7);
                hash.tag(*value);
                hash_mana_kind(hash, *kind);
            }
            ManaSymbol::PhyrexianHybrid(left, right) => {
                hash.tag(17);
                hash_mana_kind(hash, *left);
                hash_mana_kind(hash, *right);
            }
        }
    }
}
fn hash_subgame(hash: &mut CanonicalHasher, subgame: Option<crate::ResolutionSubgameDefinition>) {
    hash.bool(subgame.is_some());
    if let Some(subgame) = subgame {
        hash.tag(match subgame.decks {
            crate::SubgameDeckSource::Libraries => 1,
        });
        hash.tag(match subgame.result_players {
            crate::SubgameResultPlayers::Nonwinners => 1,
            crate::SubgameResultPlayers::Winners => 2,
            crate::SubgameResultPlayers::Participants => 3,
        });
    }
}
fn hash_abilities(hash: &mut CanonicalHasher, catalog: &DefinitionCatalog) {
    hash_len(hash, catalog.abilities.len());
    for ability in &catalog.abilities {
        hash.u32(ability.id.index());
        match ability.owner {
            crate::AbilityOwner::Face(face) => {
                hash.tag(0);
                hash.u32(face.index());
            }
            crate::AbilityOwner::Token(token) => {
                hash.tag(1);
                hash.u32(token.index());
            }
        }
        hash.u32(ability.ordinal);
        hash.tag(match ability.kind {
            AbilityKind::Spell => 1,
            AbilityKind::Activated => 2,
            AbilityKind::Triggered => 3,
            AbilityKind::Static => 4,
        });
        hash_len(hash, ability.active_zones.zones.len());
        for zone in &ability.active_zones.zones {
            hash.tag(ability_zone_tag(*zone));
        }
        hash_activation(hash, ability.activation.as_deref());
        additional_costs::hash(hash, &ability.additional_costs);
        match &ability.target_count_cost_increase {
            Some(increase) => {
                hash.bool(true);
                hash.u32(u32::from(increase.free_targets));
                hash.u32(increase.cost.index());
            }
            None => hash.bool(false),
        }
        match &ability.trigger {
            Some(trigger) => {
                hash.bool(true);
                trigger.event.hash_into(hash);
                hash_len(hash, trigger.additional_events.len());
                for event in &trigger.additional_events {
                    event.hash_into(hash);
                }
                hash.tag(trigger.step.map_or(0, crate::TriggerStep::tag));
                hash.tag(source_tap_condition_tag(trigger.source_tap_condition));
                hash.tag(match trigger.activation_cost_filter {
                    crate::TriggerActivationCostFilter::Any => 1,
                    crate::TriggerActivationCostFilter::DoesNotTapSource => 2,
                    crate::TriggerActivationCostFilter::TapsSource => 3,
                });
                hash.tag(match trigger.activation_kind_filter {
                    crate::TriggerActivationKindFilter::Any => 1,
                    crate::TriggerActivationKindFilter::Mana => 2,
                    crate::TriggerActivationKindFilter::NonMana => 3,
                    crate::TriggerActivationKindFilter::Loyalty => 4,
                    crate::TriggerActivationKindFilter::Exhaust => 5,
                    crate::TriggerActivationKindFilter::PowerUp => 6,
                    crate::TriggerActivationKindFilter::ManaOfChosenColor => 7,
                    crate::TriggerActivationKindFilter::Keyword(mask) => 32 + mask,
                });
                hash_option_dense_id(hash, trigger.condition_program);
                hash_trigger_condition(hash, trigger.intervening_condition.as_ref());
                hash_option_ability_zone(hash, trigger.from_zone);
                hash_option_ability_zone(hash, trigger.to_zone);
                hash.tag(trigger.zone_change_reason.tag());
                match &trigger.object_filter {
                    Some(predicate) => {
                        hash.bool(true);
                        hash_target_predicate(hash, predicate);
                    }
                    None => hash.bool(false),
                }
                hash.tag(trigger_controller_scope_tag(trigger.controller_scope));
                hash.bool(trigger.exclude_source);
                trigger_subject::hash(hash, trigger.subject);
                hash_len(hash, trigger.captures.len());
                for capture in &trigger.captures {
                    trigger_capture::hash(hash, *capture);
                }
                trigger_observation::hash(hash, trigger.observation_condition.as_ref());
            }
            None => hash.bool(false),
        }
        hash_resolution_payment(hash, ability.resolution_payment.as_deref());
        resolution_sacrifice::hash(hash, ability.resolution_sacrifice.as_deref());
        hash_resolution_object_choice(hash, ability.resolution_object_choice.as_deref());
        hash_resolution_number_choice(hash, ability.resolution_number_choice.as_deref());
        hash_subgame(hash, ability.resolution_subgame);
        hash_len(hash, ability.resolution_objects.len());
        for object in &ability.resolution_objects {
            match object {
                crate::ResolutionObjectDefinition::Source => hash.tag(1),
                crate::ResolutionObjectDefinition::TargetGroup(group) => {
                    hash.tag(2);
                    hash.u32(u32::from(*group));
                }
            }
        }
        hash_len(hash, ability.resolution_mana_spend_restrictions.len());
        for restriction in &ability.resolution_mana_spend_restrictions {
            mana_spend_restriction::hash(hash, *restriction);
        }
        hash_static_contributions(hash, &ability.static_contributions);
        hash_len(hash, ability.targets.len());
        for target in &ability.targets {
            hash.u32(u32::from(target.minimum));
            hash.u32(u32::from(target.maximum));
            if let Some(counter) = target.maximum_source_counter {
                hash.bytes(b"source-counter-target-maximum-v1");
                hash.i64(counter.runtime_tag());
            }
            hash_target_predicate(hash, &target.predicate);
            hash.bool(target.distinct);
            hash.tag(match target.chooser {
                crate::TargetChooser::AbilityController => 1,
                crate::TargetChooser::AbilityControllerForEachOpponent => 3,
                crate::TargetChooser::AbilityControllerForEachPlayer => 4,
                crate::TargetChooser::OpponentChosenByAbilityController => 2,
                crate::TargetChooser::EventPlayer => 5,
                crate::TargetChooser::EventObjectController => 6,
                crate::TargetChooser::DefendingPlayer => 7,
                crate::TargetChooser::Random => 8,
                crate::TargetChooser::ControllerOfFirstTarget => 9,
            });
        }
        hash_mode_choice(hash, ability.mode_choice.as_deref());
        match ability.variable_mana_requirement {
            Some(kinds) => {
                hash.bool(true);
                hash_variable_mana_requirement(hash, kinds, ability.variable_mana_life_gain_bound);
            }
            None => hash.bool(false),
        }
        hash.tag(match ability.variable_maximum {
            None => 0,
            Some(crate::VariableMaximum::ControlledSnowLands) => 1,
            Some(crate::VariableMaximum::GreatestControlledToughness) => 2,
            Some(crate::VariableMaximum::PlayersInGame) => 3,
        });
        class::hash_traits(hash, &ability.traits);
        hash_len(hash, ability.captures.len());
        for capture in &ability.captures {
            hash.u32(u32::from(capture.tag));
            hash_capture_kind(hash, capture.kind);
            hash_value_type(hash, capture.value_type);
        }
        match ability.link {
            Some(link) => {
                hash.bool(true);
                hash.u32(link.group);
                hash_ability_link_role(hash, link.role);
            }
            None => hash.bool(false),
        }
        hash_dense_ids(hash, &ability.token_definitions);
        if let Some(definition) = ability.emblem_definition {
            hash.bytes(b"attached-emblem-definition-v1");
            hash.u32(definition.index());
        }
        for definition in &ability.named_conjure_definitions {
            hash.bytes(b"named-conjure-definition-v1");
            hash.u32(definition.index());
        }
        if let Some(rule) = &ability.trigger_rule {
            trigger_rule::hash(hash, rule);
        }
        hash.u32(ability.mechanic.index());
        hash_option_dense_id(hash, ability.programs.condition);
        hash_option_dense_id(hash, ability.programs.cost);
        hash_option_dense_id(hash, ability.programs.resolution);
        hash_option_dense_id(hash, ability.programs.replacement);
        hash_dense_ids(hash, &ability.programs.continuous);
        // A row without a body hashes as before.
        if let Some(body) = ability.programs.event_body {
            hash.bytes(b"ability-event-body-v1");
            hash.u32(body.index());
        }
    }
}

fn hash_static_contributions(
    hash: &mut CanonicalHasher,
    contributions: &[crate::StaticContribution],
) {
    hash_len(hash, contributions.len());
    for contribution in contributions {
        hash.u32(contribution.program.index());
        hash_option_u16(hash, contribution.layer);
        hash_len(hash, contribution.selector.permanent_types.len());
        for card_type in &contribution.selector.permanent_types {
            hash.u32(card_type.index());
        }
        hash_len(hash, contribution.selector.excluded_permanent_types.len());
        for card_type in &contribution.selector.excluded_permanent_types {
            hash.u32(card_type.index());
        }
        hash_len(hash, contribution.selector.subtypes.len());
        for subtype in &contribution.selector.subtypes {
            hash.u32(subtype.index());
        }
        // The next field starts with an option or supertype tag. Reserve a
        // distinct prefix for intersections and retain every existing union hash.
        if contribution.selector.type_match == crate::StaticTypeMatch::All {
            hash.tag(202);
        }
        if let Some(supertype) = contribution.selector.supertype {
            hash_option_dense_id(hash, Some(supertype));
        }
        match contribution.selector.color {
            Some(color) => {
                hash.bool(true);
                hash_mana_color(hash, color);
            }
            None => hash.bool(false),
        }
        if contribution.selector.color_negated {
            hash.bool(true);
        }
        hash.tag(match contribution.selector.controller {
            crate::StaticControllerScope::Any => 1,
            crate::StaticControllerScope::SourceController => 2,
            crate::StaticControllerScope::EnchantedPlayer => 3,
            crate::StaticControllerScope::OpponentOfSourceController => 4,
        });
        for tapped in [
            contribution.selector.tapped,
            contribution.selector.source_tapped,
        ] {
            match tapped {
                Some(tapped) => {
                    hash.bool(true);
                    hash.bool(tapped);
                }
                None => hash.bool(false),
            }
        }
        hash.bool(contribution.selector.attacking);
        if contribution.selector.blocking {
            hash.tag(64);
        }
        if let Some(filter) = contribution.selector.object_filter {
            // Keep all previously compiled named counter selectors byte-for-byte stable.
            if matches!(filter, crate::StaticObjectFilter::Counter(_)) {
                hash.bytes(b"selector-with-counter-v1");
            } else {
                hash.bytes(b"selector-object-filter-v1");
            }
            hash.i64(filter.runtime_tag());
        }
        hash.tag(contribution.selector.object_relation.tag());
        if let Some(domain) = contribution.selector.object_relation.zone_domain() {
            hash.tag(domain.zones.bits());
            hash.tag(domain.subject.tag());
        }
        if let Some(colors) = contribution.selector.object_relation.spell_grant_colors() {
            hash.tag(colors);
        }
        if let Some(predicate) = &contribution.selector.predicate {
            hash.bytes(b"selector-shared-predicate-v1");
            hash_selection_predicate(hash, predicate);
        }
        permanent_condition::hash(hash, contribution.condition.as_ref());
        // Only a counted contribution adds bytes.
        if let Some(value) = contribution.value {
            hash.bytes(b"selector-counted-value-v1");
            hash.u32(value.program.index());
            hash.u32(u32::from(value.register));
        }
    }
}
fn hash_resolution_number_expression(
    hash: &mut CanonicalHasher,
    expression: &crate::ResolutionNumberExpression,
) {
    match expression {
        crate::ResolutionNumberExpression::OpponentsDamageThisTurn => hash.tag(9),
        crate::ResolutionNumberExpression::AnnouncedSpellX => hash.tag(12),
        crate::ResolutionNumberExpression::Constant(value) => {
            hash.tag(1);
            hash.i64(*value);
        }
        crate::ResolutionNumberExpression::ActivationVariable { variable } => {
            hash.tag(4);
            hash.u32(u32::from(*variable));
        }
        crate::ResolutionNumberExpression::ResolutionVariable { variable } => {
            hash.tag(6);
            hash.u32(u32::from(*variable));
        }
        crate::ResolutionNumberExpression::SourceCharacteristicCount { count } => {
            hash.tag(7);
            hash.i64(count.runtime_tag());
        }
        crate::ResolutionNumberExpression::ControllerDevotion { color } => {
            hash.tag(11);
            hash.tag(color.runtime_bit());
        }
        crate::ResolutionNumberExpression::SourcePower => hash.tag(10),
        crate::ResolutionNumberExpression::SourceCounterCount { counter } => {
            hash.tag(5);
            hash.i64(counter.runtime_tag());
        }
        crate::ResolutionNumberExpression::EmergeSacrificeToughness {
            object_index,
            otherwise,
        } => {
            hash.tag(8);
            hash.u32(u32::from(*object_index));
            hash.i64(*otherwise);
        }
        crate::ResolutionNumberExpression::ObjectManaValue { object_index } => {
            hash.tag(2);
            hash.u32(u32::from(*object_index));
        }
        crate::ResolutionNumberExpression::SubtractFloorZero {
            minuend,
            subtrahend,
        } => {
            hash.tag(3);
            hash_resolution_number_expression(hash, minuend);
            hash_resolution_number_expression(hash, subtrahend);
        }
    }
}

fn hash_resolution_number_choice(
    hash: &mut CanonicalHasher,
    choice: Option<&crate::ResolutionNumberChoiceDefinition>,
) {
    hash.bool(choice.is_some());
    if let Some(choice) = choice {
        hash.u32(u32::from(choice.variable));
        hash_resolution_number_expression(hash, &choice.minimum);
        hash_resolution_number_expression(hash, &choice.maximum);
    }
}

fn hash_resolution_object_choice(
    hash: &mut CanonicalHasher,
    choice: Option<&crate::ResolutionObjectChoiceDefinition>,
) {
    let Some(choice) = choice else {
        hash.bool(false);
        return;
    };
    hash.bool(true);
    hash_target_predicate(hash, &choice.predicate);
    hash_trigger_player(hash, choice.source_player);
    hash_trigger_player(hash, choice.chooser);
    hash.u32(u32::from(choice.minimum));
    hash.u32(u32::from(choice.maximum));
    hash.bool(choice.reveal);
}

fn hash_trigger_player(hash: &mut CanonicalHasher, player: crate::TriggerPlayer) {
    match player {
        crate::TriggerPlayer::AbilityController => hash.tag(1),
        crate::TriggerPlayer::OpponentOfAbilityController => hash.tag(8),
        crate::TriggerPlayer::FirstWillingOpponent => hash.tag(9),
        crate::TriggerPlayer::SubjectController => hash.tag(2),
        crate::TriggerPlayer::EventActor => hash.tag(10),
        crate::TriggerPlayer::ActivePlayer => hash.tag(3),
        crate::TriggerPlayer::AnyPlayer => hash.tag(6),
        crate::TriggerPlayer::DefendingPlayer => hash.tag(7),
        crate::TriggerPlayer::TargetOwner { target_group } => {
            hash.tag(4);
            hash.u32(u32::from(target_group));
        }
        crate::TriggerPlayer::TargetPlayer { target_group } => {
            hash.tag(5);
            hash.u32(u32::from(target_group));
        }
    }
}

fn hash_activation(hash: &mut CanonicalHasher, activation: Option<&crate::ActivationDefinition>) {
    let Some(activation) = activation else {
        hash.bool(false);
        return;
    };
    hash.bool(true);
    match activation.mana_cost {
        Some(cost) => {
            hash.bool(true);
            hash.u32(cost.index());
        }
        None => hash.bool(false),
    }
    // Keep the pre-counter activation hash; the counter adds a new semantic branch only when
    // present; hashing an absent optional field would move every old card.
    if let Some(counter) = activation.variable_mana_cost_counter {
        hash.tag(1);
        hash.i64(counter.runtime_tag());
    }
    if let Some(cost) = activation.dynamic_mana_cost {
        hash.tag(2);
        hash.tag(match cost {
            crate::ActivationManaCost::AttachedObjectManaCost => 1,
            crate::ActivationManaCost::Waterbend => 2,
            crate::ActivationManaCost::SourceObjectManaCost => 3,
        });
    }
    hash.tag(if activation.untaps_source {
        2
    } else {
        u8::from(activation.taps_source)
    });
    hash.bool(activation.source_disposition.is_sacrifice());
    if activation.source_disposition == crate::ActivationSourceDisposition::Exile {
        // Preserve every pre-existing none/sacrifice semantic hash. Only the
        // newly representable disposition contributes an extra discriminant.
        hash.tag(1);
    }
    if activation.source_disposition == crate::ActivationSourceDisposition::Discard {
        hash.tag(2);
    }
    if activation.source_disposition == crate::ActivationSourceDisposition::Cycle {
        hash.tag(3);
    }
    hash.bool(activation.source_counter_cost.is_some());
    if let Some(cost) = activation.loyalty_cost {
        hash.tag(8);
        match cost {
            crate::LoyaltyCost::Fixed(delta) => {
                hash.tag(1);
                hash.i64(delta);
            }
            crate::LoyaltyCost::RemoveChosenX => hash.tag(2),
        }
    }
    if let Some(cost) = activation.source_counter_cost {
        hash.i64(cost.counter.runtime_tag());
        hash.u32(cost.count);
    }
    hash.tag(
        u8::from(activation.is_mana_ability)
            | (u8::from(activation.notes_mana_kind_slot.is_some()) << 1),
    );
    if let Some(slot) = activation.notes_mana_kind_slot {
        hash.u32(u32::from(slot));
    }
    hash_len(hash, activation.mana_kind_choices.len());
    for kind in &activation.mana_kind_choices {
        hash_mana_kind(hash, *kind);
    }
    hash_len(hash, activation.mana_spend_restrictions.len());
    for restriction in &activation.mana_spend_restrictions {
        mana_spend_restriction::hash(hash, *restriction);
    }
    activation.timing.hash_into(hash);
    hash_len(hash, activation.conditions.len());
    hash_activation_conditions(hash, &activation.conditions);
    hash.tag(match activation.tracking {
        crate::ActivationTracking::Exhaust => 7,
        crate::ActivationTracking::None => 1,
        crate::ActivationTracking::ThisAbilityThisTurn => 2,
        crate::ActivationTracking::OnceEachTurn => 3,
        crate::ActivationTracking::OncePerObject => 8,
        crate::ActivationTracking::PowerUp => 6,
        crate::ActivationTracking::AtMostEachTurn(_) => 4,
        crate::ActivationTracking::AtMostEachTurnByControlledSnowBasicLand(_) => 5,
    });
    match activation.tracking {
        crate::ActivationTracking::AtMostEachTurn(count) => hash.u32(count),
        crate::ActivationTracking::AtMostEachTurnByControlledSnowBasicLand(land_type) => {
            hash.tag(land_type.runtime_bit());
        }
        _ => {}
    }
    hash.tag(activation.authority.tag());
    // Absent operands add nothing, so earlier cards keep their hashes.
    if let Some(predicate) = &activation.mana_colors_among {
        hash.tag(249);
        hash_target_predicate(hash, predicate);
    }
    if let Some(stated) = activation.variable_mana_cost_value {
        hash.tag(if stated.of_exiled_card { 248 } else { 251 });
        hash.u32(stated.value.program.index());
        hash.u32(u32::from(stated.value.register));
    }
    if let Some(adjustment) = activation.cost_adjustment {
        hash.tag(250);
        hash.u32(adjustment.program.index());
        match adjustment.count {
            crate::ActivationCostCount::Condition => hash.tag(1),
            crate::ActivationCostCount::Register(register) => {
                hash.tag(2);
                hash.u32(u32::from(register));
            }
            crate::ActivationCostCount::OfTarget(number) => {
                hash.tag(3);
                match number {
                    crate::ActivationTargetNumber::Power => hash.tag(1),
                    crate::ActivationTargetNumber::ColorCount => hash.tag(2),
                    crate::ActivationTargetNumber::Counters(counter) => {
                        hash.tag(3);
                        hash.tag(counter.tag());
                    }
                }
            }
        }
        hash.u32(adjustment.per);
        hash.tag(match adjustment.direction {
            crate::ActivationCostDirection::Increase => 1,
            crate::ActivationCostDirection::Reduction => 2,
        });
        if let Some(colored) = adjustment.colored {
            hash.tag(3);
            for units in colored.units {
                hash.tag(units);
            }
            hash.bool(colored.spills_into_generic);
        }
    }
}
fn hash_tokens(hash: &mut CanonicalHasher, catalog: &DefinitionCatalog) {
    hash_len(hash, catalog.tokens.len());
    for token in &catalog.tokens {
        if let Some(back) = token.transform_into {
            hash.tag(255);
            hash.u32(back.index());
        }
        hash.u32(token.id.index());
        hash.u32(token.name.index());
        hash.u32(token.mana_cost.index());
        hash.tag(token.colors.bits());
        hash_dense_ids(hash, &token.type_line.supertypes);
        hash_dense_ids(hash, &token.type_line.card_types);
        hash_dense_ids(hash, &token.type_line.subtypes);
        hash_number(hash, token.power.as_ref());
        hash_number(hash, token.toughness.as_ref());
        hash_dense_ids(hash, &token.abilities);
        hash_dense_ids(hash, &token.keywords);
        if token.loyalty.is_some() {
            hash.tag(253);
            hash_number(hash, token.loyalty.as_ref());
        }
        if !token.copy_changes.is_empty() {
            hash.tag(254);
            hash_len(hash, token.copy_changes.len());
            for change in &token.copy_changes {
                hash.tag(change.tag());
            }
        }
    }
}

fn hash_mode_choice(hash: &mut CanonicalHasher, choice: Option<&crate::ModeChoiceDefinition>) {
    let Some(choice) = choice else {
        hash.bool(false);
        return;
    };
    hash.bool(true);
    hash.u32(u32::from(choice.minimum));
    hash.u32(u32::from(choice.maximum));
    match choice.unchosen {
        None => {}
        Some(crate::ModeHistory::ThisTurn) => hash.bytes(b"mode-unchosen-turn-v1"),
        Some(crate::ModeHistory::ThisGame) => hash.bytes(b"mode-unchosen-game-v1"),
    }
    if choice.commander_both {
        hash.tag(5);
    }
    match choice.chooser {
        crate::ModeChooser::Controller => {}
        crate::ModeChooser::Random => hash.bytes(b"mode-chooser-random-v1"),
        crate::ModeChooser::Opponent => hash.bytes(b"mode-chooser-opponent-v1"),
    }
    if let Some(count) = &choice.maximum_condition {
        hash.bytes(b"mode-count-condition-v2");
        match count.test {
            crate::ModeCountTest::Chooser(program) => {
                hash.u32(0);
                hash.u32(program.index());
            }
            crate::ModeCountTest::SourceKicked => hash.u32(1),
            crate::ModeCountTest::PaidTimes(limit) => {
                hash.u32(3);
                hash.u32(u32::from(limit));
            }
            crate::ModeCountTest::Value { program, register } => {
                hash.u32(2);
                hash.u32(program.index());
                hash.u32(u32::from(register));
            }
        }
        hash.u32(u32::from(count.minimum));
        hash.u32(u32::from(count.otherwise));
    }
    if choice.allow_repetition {
        hash.bytes(b"mode-repetition-v1");
    }
    if !choice.weights.is_empty() {
        hash.bytes(b"mode-weights-v1");
        hash_len(hash, choice.weights.len());
        for weight in &choice.weights {
            hash.u32(u32::from(*weight));
        }
    }
    if !choice.spree_costs.is_empty() {
        hash.tag(3);
        hash_len(hash, choice.spree_costs.len());
        for cost in &choice.spree_costs {
            hash.u32(cost.index());
        }
    }
    if let Some(awaken) = &choice.awaken {
        hash.tag(4);
        hash.u32(awaken.mana_cost.index());
        hash.u32(u32::from(awaken.amount));
    }
    if let Some(cost) = &choice.cleave {
        hash.tag(6);
        hash.u32(cost.mana_cost.index());
        hash.u32(cost.mechanic.index());
    }
    if let Some(cost) = choice.overload {
        hash.tag(2);
        hash.u32(cost.index());
    }
    if let Some(cost) = &choice.entwine {
        hash.tag(1);
        hash.u32(cost.mana_cost.index());
        additional_costs::hash(hash, &cost.additional_costs);
    }
    if let Some(cost) = &choice.escalate {
        hash.tag(7);
        hash.u32(cost.mana_cost.index());
        additional_costs::hash(hash, &cost.additional_costs);
    }
    match &choice.branch {
        None => {}
        Some(crate::CastingBranch::Kicker) => hash.bytes(b"casting-branch-kicker-v1"),
        Some(crate::CastingBranch::Gift) => hash.bytes(b"casting-branch-gift-v1"),
        Some(crate::CastingBranch::Madness) => hash.bytes(b"casting-branch-madness-v1"),
        Some(crate::CastingBranch::Teamwork) => hash.bytes(b"casting-branch-teamwork-v1"),
        Some(crate::CastingBranch::TeamworkBoth) => {
            hash.bytes(b"casting-branch-teamwork-both-v1");
        }
        Some(crate::CastingBranch::KickerModes) => {
            hash.bytes(b"casting-branch-kicker-modes-v1");
        }
        Some(crate::CastingBranch::Bargain) => hash.bytes(b"casting-branch-bargain-v1"),
        Some(crate::CastingBranch::AdditionalCost(cost)) => {
            hash.bytes(b"casting-branch-cost-v1");
            hash.u32(cost.mana_cost.index());
            additional_costs::hash(hash, &cost.additional_costs);
        }
    }
    hash_len(hash, choice.modes.len());
    for mode in &choice.modes {
        hash.u32(mode.ordinal);
        hash_len(hash, mode.targets.len());
        for target in &mode.targets {
            hash.u32(u32::from(target.minimum));
            hash.u32(u32::from(target.maximum));
            if let Some(counter) = target.maximum_source_counter {
                hash.bytes(b"source-counter-target-maximum-v1");
                hash.i64(counter.runtime_tag());
            }
            hash_target_predicate(hash, &target.predicate);
            hash.bool(target.distinct);
            hash.tag(match target.chooser {
                crate::TargetChooser::AbilityController => 1,
                crate::TargetChooser::AbilityControllerForEachOpponent => 3,
                crate::TargetChooser::AbilityControllerForEachPlayer => 4,
                crate::TargetChooser::OpponentChosenByAbilityController => 2,
                crate::TargetChooser::EventPlayer => 5,
                crate::TargetChooser::EventObjectController => 6,
                crate::TargetChooser::DefendingPlayer => 7,
                crate::TargetChooser::Random => 8,
                crate::TargetChooser::ControllerOfFirstTarget => 9,
            });
        }
        hash.u32(mode.program.index());
        if let Some(choice) = mode.resolution_object_choice.as_deref() {
            hash.tag(3);
            hash_resolution_object_choice(hash, Some(choice));
        }
        if !mode.continuous_programs.is_empty() {
            hash.tag(2);
            hash_len(hash, mode.continuous_programs.len());
            for contribution in &mode.continuous_programs {
                hash.u32(contribution.index());
            }
        }
        if !mode.token_definitions.is_empty() {
            hash.tag(1);
            hash_len(hash, mode.token_definitions.len());
            for token in &mode.token_definitions {
                hash.u32(token.index());
            }
        }
    }
}

fn hash_layout(hash: &mut CanonicalHasher, value: Layout) {
    hash.tag(match value {
        Layout::Adventure => 1,
        Layout::ArtSeries => 2,
        Layout::Augment => 3,
        Layout::Case => 4,
        Layout::Class => 5,
        Layout::DoubleFacedToken => 6,
        Layout::Emblem => 7,
        Layout::Flip => 8,
        Layout::FrontCard => 9,
        Layout::Host => 10,
        Layout::Leveler => 11,
        Layout::Meld => 12,
        Layout::ModalDfc => 13,
        Layout::Mutate => 14,
        Layout::Normal => 15,
        Layout::Planar => 16,
        Layout::Prepare => 17,
        Layout::Prototype => 18,
        Layout::Saga => 19,
        Layout::Scheme => 20,
        Layout::Split => 21,
        Layout::Token => 22,
        Layout::Transform => 23,
        Layout::Vanguard => 24,
    });
}

pub(super) fn hash_mana_color(hash: &mut CanonicalHasher, value: ManaColor) {
    hash.tag(match value {
        ManaColor::White => 1,
        ManaColor::Blue => 2,
        ManaColor::Black => 3,
        ManaColor::Red => 4,
        ManaColor::Green => 5,
        ManaColor::Colorless => 6,
    });
}

/// Hashes a color list in its stored order, which rules text renders directly.
fn hash_mana_colors(hash: &mut CanonicalHasher, colors: &[ManaColor]) {
    hash_len(hash, colors.len());
    for color in colors {
        hash_mana_color(hash, *color);
    }
}

/// Reserved beyond the six single mana-kind tags for a multi-kind set.
const MANA_KIND_SET_TAG: u8 = 7;

fn hash_mana_kind(hash: &mut CanonicalHasher, value: ManaKind) {
    hash.tag(match value {
        ManaKind::White => 1,
        ManaKind::Blue => 2,
        ManaKind::Black => 3,
        ManaKind::Red => 4,
        ManaKind::Green => 5,
        ManaKind::Colorless => 6,
    });
}

/// One admitted kind with no life-gain bound keeps the exact encoding this
/// restriction had before it became a set; any other shape is tagged.
fn hash_variable_mana_requirement(
    hash: &mut CanonicalHasher,
    kinds: crate::ManaKindSet,
    life_gain_bound: Option<ManaKind>,
) {
    if let (Some(kind), None) = (kinds.single_kind(), life_gain_bound) {
        hash_mana_kind(hash, kind);
        return;
    }
    hash.tag(MANA_KIND_SET_TAG);
    hash.tag(kinds.bits());
    match life_gain_bound {
        Some(kind) => {
            hash.bool(true);
            hash_mana_kind(hash, kind);
        }
        None => hash.bool(false),
    }
}

fn hash_option_mana_kinds(hash: &mut CanonicalHasher, values: Option<&[ManaKind]>) {
    match values {
        Some(values) => {
            hash.bool(true);
            hash_len(hash, values.len());
            for value in values {
                hash_mana_kind(hash, *value);
            }
        }
        None => hash.bool(false),
    }
}

fn hash_option_dense_id<K>(hash: &mut CanonicalHasher, value: Option<vizier_core::DenseId<K>>) {
    match value {
        Some(value) => {
            hash.bool(true);
            hash.u32(value.index());
        }
        None => hash.bool(false),
    }
}

fn hash_option_u16(hash: &mut CanonicalHasher, value: Option<u16>) {
    match value {
        Some(value) => {
            hash.bool(true);
            hash.u32(u32::from(value));
        }
        None => hash.bool(false),
    }
}

const fn ability_zone_tag(value: AbilityZone) -> u8 {
    match value {
        AbilityZone::Any => 1,
        AbilityZone::Library => 2,
        AbilityZone::Hand => 3,
        AbilityZone::Battlefield => 4,
        AbilityZone::Graveyard => 5,
        AbilityZone::Stack => 6,
        AbilityZone::Exile => 7,
        AbilityZone::Command => 8,
        AbilityZone::Ante => 9,
        AbilityZone::Sideboard => 10,
    }
}

const fn ability_trait_tag(value: AbilityTrait) -> u8 {
    match value {
        AbilityTrait::ManaAbility => 1,
        AbilityTrait::LoyaltyAbility => 2,
        AbilityTrait::CharacteristicDefining => 3,
        AbilityTrait::SpellAbility => 4,
        AbilityTrait::TriggeredAbility => 5,
        AbilityTrait::StaticAbility => 6,
        AbilityTrait::AuraSpell => 7,
        AbilityTrait::UsesAttachedObject => 8,
        AbilityTrait::TargetsEqualChosenX => 9,
        AbilityTrait::Rampage => 10,
        AbilityTrait::AttachesTargetToTarget => 11,
        AbilityTrait::CardNameSelfReference => 12,
        AbilityTrait::ChosenXEqualsOpponentGraveyardArtifactOrCreatureCount => 13,
        AbilityTrait::DistributesChosenXAmongTargets => 14,
        AbilityTrait::DistributesCountAmongTargets => 26,
        AbilityTrait::DistributesUpToCountAmongTargets => 33,
        AbilityTrait::ModesTargetDifferentPlayers => 27,
        AbilityTrait::OptionalResolution => 15,
        AbilityTrait::XNotZero => 28,
        AbilityTrait::ResolvesWithIllegalTargets => 53,
        AbilityTrait::ChosenCostObjects(relation) => match relation {
            crate::CostObjectRelation::ShareName => 29,
            crate::CostObjectRelation::ShareColor => 30,
            crate::CostObjectRelation::ShareCreatureType => 31,
            crate::CostObjectRelation::DifferentNames => 32,
        },
        AbilityTrait::ChooseModesOnResolution => 22,
        AbilityTrait::ClassLevel(_) => 17,
        AbilityTrait::Solved => 21,
        AbilityTrait::LevelRange { .. } => 19,
        AbilityTrait::Equip => 16,
        AbilityTrait::Reconfigure => 20,
        AbilityTrait::ShortCardNameSelfReference => 18,
        AbilityTrait::TriggerOnceEachTurn => 23,
        AbilityTrait::TriggerOnlyOnce => 24,
        AbilityTrait::TriggerTimesEachTurn(_) => 25,
    }
}

const fn target_controller_relation_tag(value: crate::TargetControllerRelation) -> u8 {
    match value {
        crate::TargetControllerRelation::Any => 1,
        crate::TargetControllerRelation::SourceController => 2,
        crate::TargetControllerRelation::OpponentOfSourceController => 3,
        crate::TargetControllerRelation::NotSourceController => 4,
        crate::TargetControllerRelation::ControllerControlsBasicLand(land_type) => {
            4 + land_type.runtime_bit()
        }
    }
}

/// The values that the predicate of a target reads, by position.
fn hash_target_inputs(hash: &mut CanonicalHasher, inputs: &[crate::TargetPredicateInput]) {
    hash_len(hash, inputs.len());
    for input in inputs {
        match input {
            crate::TargetPredicateInput::Source => hash.tag(3),
            crate::TargetPredicateInput::Controller => hash.tag(1),
            crate::TargetPredicateInput::Subtype(subtype) => {
                hash.tag(2);
                hash.u32(subtype.index());
            }
            crate::TargetPredicateInput::ChosenX => hash.tag(4),
            crate::TargetPredicateInput::EventPlayer => hash.tag(6),
            crate::TargetPredicateInput::EventAmount => hash.tag(7),
            crate::TargetPredicateInput::SourceTimesKicked => hash.tag(12),
            crate::TargetPredicateInput::ControllerGraveyardSize => hash.tag(15),
            crate::TargetPredicateInput::ScaledX { times, plus } => {
                hash.tag(14);
                hash.tag(*times);
                hash.tag(*plus);
            }
            crate::TargetPredicateInput::SourceSuccessor => hash.tag(8),
            crate::TargetPredicateInput::EventSuccessor => hash.tag(13),
            crate::TargetPredicateInput::DefendingPlayer => hash.tag(9),
            crate::TargetPredicateInput::ActivePlayer => hash.tag(10),
            crate::TargetPredicateInput::EventObject(number) => {
                hash.tag(11);
                hash.u32(u32::from(number.tag()));
            }
            crate::TargetPredicateInput::Counted { program, register } => {
                hash.tag(5);
                hash.u32(program.index());
                hash.u32(u32::from(*register));
            }
        }
    }
}

pub(super) fn hash_target_predicate(hash: &mut CanonicalHasher, value: &TargetPredicate) {
    if target_predicate::hash_additional(hash, value) {
        return;
    }
    match value {
        TargetPredicate::SameController(inner) => {
            hash.tag(89);
            hash_target_predicate(hash, inner);
        }
        TargetPredicate::SameOwner(inner) => {
            hash.tag(103);
            hash_target_predicate(hash, inner);
        }
        TargetPredicate::Related { relation, inner } => {
            hash.tag(105);
            hash.tag(relation.tag());
            match relation {
                crate::TargetRelation::TotalAtMost { property, limit } => {
                    hash.tag(property.tag());
                    match limit {
                        crate::TargetLimit::Constant(limit) => {
                            hash.tag(1);
                            hash.i64(i64::from(*limit));
                        }
                        crate::TargetLimit::Input(input) => {
                            hash.tag(2);
                            hash_target_inputs(hash, std::slice::from_ref(input));
                        }
                    }
                }
                crate::TargetRelation::OtherThanTargets { target_group }
                | crate::TargetRelation::ControlledByTargetPlayer { target_group }
                | crate::TargetRelation::SharesTypeWithTargets { target_group, .. }
                | crate::TargetRelation::AttachedToTargets { target_group } => {
                    hash.u32(u32::from(*target_group));
                    if let crate::TargetRelation::SharesTypeWithTargets { listed, .. } = relation
                        && *listed != 0
                    {
                        hash.tag(*listed);
                    }
                }
                crate::TargetRelation::AtMostTargets {
                    target_group,
                    number,
                } => {
                    hash.u32(u32::from(*target_group));
                    hash.tag(number.tag());
                }
                crate::TargetRelation::ExactCount(input) => {
                    hash_target_inputs(hash, std::slice::from_ref(input));
                }
                crate::TargetRelation::DifferentNames
                | crate::TargetRelation::DifferentControllers
                | crate::TargetRelation::DifferentOwners
                | crate::TargetRelation::DifferentManaValues
                | crate::TargetRelation::DifferentPowers
                | crate::TargetRelation::SharedCardType
                | crate::TargetRelation::SharedCreatureType
                | crate::TargetRelation::OneOfEachCardType
                | crate::TargetRelation::OneOfEachColor
                | crate::TargetRelation::AdditionalPerKick
                | crate::TargetRelation::AtAnnouncement => {}
            }
            hash_target_predicate(hash, inner);
        }
        TargetPredicate::UpToCount { count, inner } => {
            hash.tag(104);
            hash_target_inputs(hash, std::slice::from_ref(count));
            hash_target_predicate(hash, inner);
        }
        TargetPredicate::ObjectMatching {
            domain,
            predicate,
            inputs,
        } => {
            hash.tag(domain.predicate_tag());
            vizier_rules::program_hash::hash_predicate(hash, predicate);
            hash_target_inputs(hash, inputs);
        }
        TargetPredicate::KindsMatching { kinds, inputs } => {
            hash.tag(110);
            hash.u32(u32::try_from(kinds.len()).unwrap_or(u32::MAX));
            for (domain, predicate) in kinds {
                hash.tag(domain.predicate_tag());
                vizier_rules::program_hash::hash_predicate(hash, predicate);
            }
            hash_target_inputs(hash, inputs);
        }
        TargetPredicate::ActivatedOrTriggeredAbility => hash.tag(77),
        TargetPredicate::StackObject(filter) => {
            hash.tag(99);
            hash.tag(filter.kinds.bits());
            hash.u32(u32::try_from(filter.spell_types.len()).unwrap_or(u32::MAX));
            for card_type in &filter.spell_types {
                hash.u32(card_type.index());
            }
            hash.tag(filter.sole.map_or(0, crate::SoleTarget::tag));
            hash.tag(filter.controller.map_or(0, crate::StackController::tag));
            hash.u32(u32::try_from(filter.source_types.len()).unwrap_or(u32::MAX));
            for card_type in &filter.source_types {
                hash.u32(card_type.index());
            }
            if let Some(matching) = &filter.matching {
                hash.bytes(b"stack-object-matching-v1");
                vizier_rules::program_hash::hash_predicate(hash, &matching.predicate);
                hash_target_inputs(hash, &matching.inputs);
            }
        }
        TargetPredicate::Any => hash.tag(1),
        TargetPredicate::Player => hash.tag(2),
        TargetPredicate::CreatureOrPlaneswalker => hash.tag(70),
        TargetPredicate::PlayerOrPlaneswalker => hash.tag(54),
        TargetPredicate::PlayerAttackedThisTurn => hash.tag(57),
        TargetPredicate::PlayerHolding { program } => {
            hash.tag(109);
            hash.u32(program.index());
        }
        TargetPredicate::OpponentPlayer => hash.tag(20),
        TargetPredicate::OpponentPlayerOrPlaneswalker => hash.tag(38),
        TargetPredicate::Spell => hash.tag(4),
        TargetPredicate::SpellWithSingleTarget => hash.tag(31),
        TargetPredicate::SpellNoncreature => hash.tag(51),
        TargetPredicate::SpellWithSingleTargetAtChosenXHalfManaValue => {
            hash.tag(55);
        }
        TargetPredicate::Permanent => hash.tag(5),
        TargetPredicate::CreatureWithAttachedAura => hash.tag(84),
        TargetPredicate::PermanentTypes(card_types) => {
            hash.tag(6);
            hash_dense_ids(hash, card_types);
        }
        TargetPredicate::SnowLand => hash.tag(65),
        TargetPredicate::ActivatedAbilityFromSourceTypes(card_types) => {
            hash.tag(34);
            hash_dense_ids(hash, card_types);
        }
        TargetPredicate::OpponentPermanentTypes(_)
        | TargetPredicate::GiftConditionalSpellTypes(_)
        | TargetPredicate::TeamworkConditionalManaValue { .. } => {
            unreachable!("additional target hash handled above")
        }
        TargetPredicate::SpellTypes(card_types) => {
            hash.tag(25);
            hash_len(hash, card_types.len());
            for card_type in card_types {
                hash.u32(card_type.index());
            }
        }
        TargetPredicate::SpellCharacteristics { .. }
        | TargetPredicate::SpellTargetingSourceControllerPermanent { .. }
        | TargetPredicate::PermanentTypesMatchingTarget { .. }
        | TargetPredicate::CreatureWithoutSharedTypesWithTarget { .. }
        | TargetPredicate::PermanentOtherThanTarget { .. }
        | TargetPredicate::PermanentTypesOtherThanTarget { .. }
        | TargetPredicate::FaceDownCreature
        | TargetPredicate::NonCommanderCreature
        | TargetPredicate::PermanentNotEnchanted
        | TargetPredicate::Historic
        | TargetPredicate::PermanentTypesOtherThanAttachedObject(_) => {
            unreachable!("additional target predicates are hashed before dispatch")
        }
        TargetPredicate::AttackingOrBlockingCreature => hash.tag(59),
        TargetPredicate::SpellCardTypesTargetingSourceControllerPermanent { .. }
        | TargetPredicate::CreatureBlockedBySource
        | TargetPredicate::CreatureBlockingOrBlockedBySource => {
            target_predicate::hash_capability_target(hash, value);
        }
        TargetPredicate::BlockingCreature => hash.tag(7),
        TargetPredicate::BlockingCreatureControlledBy(controller) => {
            hash.tag(51);
            hash.tag(target_controller_relation_tag(*controller));
        }
        TargetPredicate::BlockedAttackingCreature => hash.tag(36),
        TargetPredicate::CreatureDealtDamageThisTurn => hash.tag(58),
        TargetPredicate::PermanentEnteredThisTurn {
            card_types,
            tokens_only,
        } => {
            hash.tag(93);
            hash_dense_ids(hash, card_types);
            hash.bool(*tokens_only);
        }
        TargetPredicate::DefendingPlayerCreature => hash.tag(19),
        TargetPredicate::AttackingSourceControllerCreature { excluded_keywords } => {
            hash.tag(39);
            hash_len(hash, excluded_keywords.len());
            for keyword in excluded_keywords {
                hash.u32(keyword.index());
            }
        }
        TargetPredicate::DefendingPlayerPermanentTypes(card_types) => {
            hash.tag(47);
            hash_dense_ids(hash, card_types);
        }
        TargetPredicate::TappedCreature => hash.tag(10),
        TargetPredicate::TappedCreatureControlledBy(controller) => {
            target_tapped::hash(hash, *controller, true);
        }
        TargetPredicate::UntappedCreatureControlledBy(controller) => {
            target_tapped::hash(hash, *controller, false);
        }
        TargetPredicate::CreaturePowerAtMost(maximum) => {
            hash.tag(21);
            hash.i64(*maximum);
        }
        TargetPredicate::CreaturePowerToughness { power, toughness } => {
            hash.tag(45);
            hash.i64(*power);
            hash.i64(*toughness);
        }
        TargetPredicate::CreatureToughnessAtMost {
            maximum,
            controller,
        } => {
            hash.tag(44);
            hash.i64(*maximum);
            hash.tag(target_controller_relation_tag(*controller));
        }
        TargetPredicate::PermanentColors(colors) => {
            hash.tag(11);
            hash_mana_colors(hash, colors);
        }
        TargetPredicate::PermanentTypeColors { card_types, colors } => {
            hash.tag(35);
            hash_dense_ids(hash, card_types);
            hash_len(hash, colors.len());
            for color in colors {
                hash_mana_color(hash, *color);
            }
        }
        TargetPredicate::PermanentSubtypes(subtypes) => {
            hash.tag(12);
            hash_dense_ids(hash, subtypes);
        }
        TargetPredicate::SpellSubtypes(_) | TargetPredicate::PermanentTypesOrSubtypes { .. } => {
            unreachable!("hashed above")
        }
        TargetPredicate::PermanentWithoutSubtypes(subtypes) => {
            hash.tag(15);
            hash_len(hash, subtypes.len());
            for subtype in subtypes {
                hash.u32(subtype.index());
            }
        }
        TargetPredicate::ActivePlayerContinuousCreatureWithoutSubtypes(subtypes) => {
            hash.tag(22);
            hash_len(hash, subtypes.len());
            for subtype in subtypes {
                hash.u32(subtype.index());
            }
        }
        TargetPredicate::PermanentCharacteristics { .. } => {
            target_predicate::hash_permanent_characteristics(hash, value);
        }
        TargetPredicate::WhiteEnchantmentWithoutCumulativeUpkeep => hash.tag(41),
        TargetPredicate::PermanentWithoutKeyword {
            required_types,
            keyword,
        } => {
            hash.tag(37);
            hash_dense_ids(hash, required_types);
            hash.u32(keyword.index());
        }
        TargetPredicate::SourceControllerPermanentTypes(card_types) => {
            hash.tag(24);
            hash_dense_ids(hash, card_types);
        }
        predicate @ (TargetPredicate::PermanentAttachedToTypes { .. }
        | TargetPredicate::PermanentAttachedToTypesByController { .. }) => {
            target_predicate::hash_attachment(hash, predicate);
        }
        TargetPredicate::ObjectNumericComparison(comparison) => {
            target_predicate::hash_numeric(hash, comparison);
        }
        TargetPredicate::SpellColors(colors) => {
            hash.tag(13);
            hash_mana_colors(hash, colors);
        }
        TargetPredicate::SpellTargetingSource => hash.tag(32),
        TargetPredicate::SpellOrPermanent => hash.tag(8),
        TargetPredicate::SpellOrPermanentColors(colors) => {
            hash.tag(14);
            hash_mana_colors(hash, colors);
        }
        TargetPredicate::SpellOrPermanentColorsConditional(colors) => {
            hash.tag(38);
            hash_mana_colors(hash, colors);
        }
        TargetPredicate::SpellOrCreatureColors(colors) => {
            hash.tag(37);
            hash_mana_colors(hash, colors);
        }
        TargetPredicate::SourceControllerGraveyardCreatureWithMutate => hash.tag(250),
        TargetPredicate::CapturedDamageRecipientCreature
        | TargetPredicate::SourceControllerZoneCards { .. }
        | TargetPredicate::SourceControllerZoneCardsWithColors { .. }
        | TargetPredicate::ZoneCards { .. }
        | TargetPredicate::TargetPlayerZoneCards { .. }
        | TargetPredicate::SourceControllerZoneCreatureCardsWithAnySubtype { .. }
        | TargetPredicate::SourceControllerZoneCardsWithAnySubtype { .. }
        | TargetPredicate::SourceControllerZoneCardsWithTypesAndManaValue { .. }
        | TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue { .. } => {
            unreachable!("zone predicates are hashed before dispatch")
        }
        TargetPredicate::CapturedCombatDamageGraveyardSpell => hash.tag(78),
        TargetPredicate::SourceControllerLibraryCardWithSourceManaValue => hash.tag(79),
        TargetPredicate::SourceControllerLibraryCreatureCardWithSourceManaValue => hash.tag(108),
        TargetPredicate::AnteCard => hash.tag(18),
    }
}

/// Hashes the zone-card predicates, which share a tag, zone and card types.
fn hash_zone_cards_target(hash: &mut CanonicalHasher, value: &TargetPredicate) {
    match value {
        predicate @ (TargetPredicate::SourceControllerZoneCreatureCardsWithAnySubtype {
            ..
        }
        | TargetPredicate::SourceControllerZoneCardsWithAnySubtype { .. }
        | TargetPredicate::SourceControllerZoneCardsWithTypesAndManaValue { .. }
        | TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
            ..
        }) => {
            zone_characteristics::hash(hash, predicate);
        }
        TargetPredicate::SourceControllerZoneCards { zone, card_types } => {
            hash.tag(9);
            hash.tag(ability_zone_tag(*zone));
            hash_len(hash, card_types.len());
            for card_type in card_types {
                hash.u32(card_type.index());
            }
        }

        TargetPredicate::SourceControllerZoneCardsWithColors {
            zone,
            card_types,
            colors,
        } => {
            hash.tag(33);
            hash.tag(ability_zone_tag(*zone));
            hash_len(hash, card_types.len());
            for card_type in card_types {
                hash.u32(card_type.index());
            }
            hash_len(hash, colors.len());
            for color in colors {
                hash_mana_color(hash, *color);
            }
        }
        TargetPredicate::ZoneCards {
            zone,
            card_types,
            required_supertypes,
            required_subtypes,
        } => {
            hash.tag(if required_supertypes.is_empty() {
                26
            } else {
                56
            });
            hash.tag(ability_zone_tag(*zone));
            hash_len(hash, card_types.len());
            for card_type in card_types {
                hash.u32(card_type.index());
            }
            if !required_supertypes.is_empty() {
                hash_dense_ids(hash, required_supertypes);
            }
            if !required_subtypes.is_empty() {
                hash_dense_ids(hash, required_subtypes);
            }
        }
        TargetPredicate::TargetPlayerZoneCards {
            zone,
            card_types,
            player_target_group,
        } => {
            hash.tag(27);
            hash.tag(ability_zone_tag(*zone));
            hash_len(hash, card_types.len());
            for card_type in card_types {
                hash.u32(card_type.index());
            }
            hash.u32(u32::from(*player_target_group));
        }
        _ => unreachable!("zone-card hash helper received another predicate"),
    }
}

const fn trigger_controller_scope_tag(value: TriggerControllerScope) -> u8 {
    match value {
        TriggerControllerScope::Any => 1,
        TriggerControllerScope::SourceController => 2,
        TriggerControllerScope::AttachedController => 3,
        TriggerControllerScope::OpponentOfSourceController => 4,
        TriggerControllerScope::ChosenPlayer => 5,
    }
}

const fn source_tap_condition_tag(condition: crate::SourceTapCondition) -> u8 {
    match condition {
        crate::SourceTapCondition::Any => 1,
        crate::SourceTapCondition::Tapped => 2,
        crate::SourceTapCondition::Untapped => 3,
    }
}

pub(super) fn hash_option_ability_zone(hash: &mut CanonicalHasher, value: Option<AbilityZone>) {
    match value {
        Some(zone) => {
            hash.bool(true);
            hash.tag(ability_zone_tag(zone));
        }
        None => hash.bool(false),
    }
}
const fn component_kind_tag(value: ComponentKind) -> u8 {
    match value {
        ComponentKind::ComboPiece => 1,
        ComponentKind::MeldPart => 2,
        ComponentKind::MeldResult => 3,
        ComponentKind::Token => 4,
    }
}

fn hash_dense_ids<K>(hash: &mut CanonicalHasher, values: &[vizier_core::DenseId<K>]) {
    hash_len(hash, values.len());
    for value in values {
        hash.u32(value.index());
    }
}

include!("hash_resolution_selection.rs");
