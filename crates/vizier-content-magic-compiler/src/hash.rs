#[path = "hash_splice.rs"]
mod splice;
use vizier_core::{CanonicalHasher, Hash256};

use crate::{
    AbilityLinkRole, AbilityZone, CardCastingRestriction, CardDeckRestriction, CompiledAbility,
    CompiledCard, ComponentKind, Layout, ManaColor, NumberExpr, PartnerAbility,
};

#[path = "hash_trigger_captures.rs"]
mod trigger_captures;

#[path = "hash_program.rs"]
mod program;
pub(super) use program::types::hash_mana_cost;
pub(crate) use program::{hash_effect_player, hash_object_set_selector};
#[path = "hash_target_spec.rs"]
pub(crate) mod target_spec;

use program::{hash_ability_spec, hash_number, hash_programs};
pub(crate) use program::{hash_effect_recipient, hash_effect_spec};
pub(crate) use program::{hash_static_selector, hash_token_definition, hash_token_spec};

pub(crate) fn hash_token_identities(hash: &mut CanonicalHasher, token: &crate::TokenSpec) {
    if !token.ability_identities.is_empty() {
        hash.bytes(b"token-ability-identities-v1");
        hash_len(hash, token.ability_identities.len());
        for (ordinal, identity) in &token.ability_identities {
            hash_len(hash, *ordinal);
            hash.bytes(&identity.0);
        }
    }
}

pub(crate) fn ability_ast_hash(ast: &crate::AbilityAst) -> Hash256 {
    let mut hash = CanonicalHasher::new(b"vizier-token-ability-spec-v1");
    hash_ability_ast(&mut hash, ast);
    hash.finish()
}

pub(crate) fn hash_ability_ast(hash: &mut CanonicalHasher, ast: &crate::AbilityAst) {
    hash_ability_spec(hash, &crate::AbilitySpec::from_ast(ast));
    if let crate::AbilityAst::StaticGrantAbility { granted, .. } = ast {
        hash.tag(1);
        hash_ability_ast(hash, granted);
    }
}

pub(crate) fn hash_number_expr(hash: &mut CanonicalHasher, number: &NumberExpr) {
    hash_number(hash, Some(number));
}

pub(crate) fn hash_zone_move_destination(
    hash: &mut CanonicalHasher,
    destination: crate::ZoneMoveDestination,
) {
    program::hash_zone_move_destination(hash, destination);
}

impl CompiledCard {
    #[must_use]
    pub fn structured_evidence_hash(&self) -> Hash256 {
        let mut hash = CanonicalHasher::new(b"vizier-structured-card-evidence-v1");
        hash.bytes(self.card.oracle_id.as_bytes());
        if let Some(local) = &self.card.local_id {
            hash.bytes(b"vizier-local-card-v1");
            hash.bytes(local.namespace.as_bytes());
            hash.bytes(local.card.as_bytes());
            hash.u32(local.revision);
        }
        hash.bytes(self.card.name.as_bytes());
        hash_len(&mut hash, self.card.original_set_codes.len());
        for code in &self.card.original_set_codes {
            hash.u64(code.raw());
        }
        hash_layout(&mut hash, self.card.layout);
        hash_strings(&mut hash, &self.card.keywords);
        hash_option_strings(&mut hash, self.card.produced_mana.as_deref());
        hash_option_strings(&mut hash, self.card.color_identity.as_deref());
        hash_len(&mut hash, self.card.components.len());
        for component in &self.card.components {
            hash.bytes(component.external_id.as_bytes());
            hash.tag(match component.kind {
                ComponentKind::ComboPiece => 1,
                ComponentKind::MeldPart => 2,
                ComponentKind::MeldResult => 3,
                ComponentKind::Token => 4,
            });
            hash.bytes(component.name.as_bytes());
            hash.bytes(component.type_line.as_bytes());
            hash_option_string(&mut hash, component.source_uri.as_deref());
        }
        hash.u32(self.card.printing.source_schema_version);
        hash_option_string(&mut hash, self.card.printing.printing_id.as_deref());
        hash_option_string(&mut hash, self.card.printing.set_code.as_deref());
        hash_option_string(&mut hash, self.card.printing.collector_number.as_deref());
        hash_strings(&mut hash, &self.card.printing.games);
        hash_option_string(&mut hash, self.card.printing.source_uri.as_deref());
        hash_strings(&mut hash, &self.card.unconsumed_source_keys);
        hash_len(&mut hash, self.card.deck_restrictions.len());
        for restriction in &self.card.deck_restrictions {
            hash.tag(match restriction {
                CardDeckRestriction::RequiresAnte => 1,
                CardDeckRestriction::CanBeCommander => 2,
                CardDeckRestriction::UnlimitedCopies => 3,
                CardDeckRestriction::Partner(PartnerAbility::Partner) => 4,
                CardDeckRestriction::Partner(PartnerAbility::CharacterSelect) => 5,
                CardDeckRestriction::Partner(PartnerAbility::FatherAndSon) => 6,
                CardDeckRestriction::Partner(PartnerAbility::FriendsForever) => 7,
                CardDeckRestriction::Partner(PartnerAbility::Survivors) => 8,
                CardDeckRestriction::Partner(PartnerAbility::With(_)) => 9,
                CardDeckRestriction::Partner(PartnerAbility::ChooseBackground) => 10,
                CardDeckRestriction::Partner(PartnerAbility::DoctorsCompanion) => 11,
                CardDeckRestriction::CommanderPair(_) => 12,
                CardDeckRestriction::CommanderDeck(_) => 13,
                CardDeckRestriction::CopyLimit(_) => 14,
                CardDeckRestriction::AttractionLights(_) => 15,
            });
            match restriction {
                CardDeckRestriction::CommanderPair(pairing) => hash.tag(pairing.code()),
                CardDeckRestriction::CommanderDeck(allowance) => hash.tag(allowance.code()),
                CardDeckRestriction::CopyLimit(limit) => hash.tag(*limit),
                CardDeckRestriction::AttractionLights(lights) => hash.tag(*lights),
                CardDeckRestriction::RequiresAnte
                | CardDeckRestriction::CanBeCommander
                | CardDeckRestriction::UnlimitedCopies
                | CardDeckRestriction::Partner(_) => {}
            }
        }
        if let Some(partner) = &self.card.partner_with {
            hash.bytes(b"vizier-partner-with-v1");
            hash.bytes(partner.as_bytes());
        }
        hash_len(&mut hash, self.card.casting_restrictions.len());
        for restriction in &self.card.casting_restrictions {
            hash.tag(match restriction {
                CardCastingRestriction::DeclareBlockersStep => 2,
                CardCastingRestriction::CombatBeforeBlockers => 3,
                CardCastingRestriction::BeforeCombatDamage => 4,
                CardCastingRestriction::NoPermanentNamedOnBattlefield => 9,
                CardCastingRestriction::NoUntappedPermanentTargets => 12,
                CardCastingRestriction::NoUntappedCreatureTargets => 13,
                CardCastingRestriction::FlashIfTargetsControlledPermanent => 14,
            });
        }
        hash_len(&mut hash, self.card.faces.len());
        if let Some(dungeon) = &self.card.dungeon {
            crate::source_dungeon::hash_geometry(&mut hash, dungeon);
        }
        for face in &self.card.faces {
            if let Some(gift) = face.gift {
                hash.tag(0xBC);
                hash.tag(gift.tag());
            }
            hash_option_string(&mut hash, face.oracle_id.as_deref());
            hash.bytes(face.name.as_bytes());
            hash_strings(&mut hash, &face.mana_symbols);
            hash_strings(&mut hash, &face.type_line.supertypes);
            hash_strings(&mut hash, &face.type_line.card_types);
            hash_strings(&mut hash, &face.type_line.subtypes);
            hash.bytes(face.oracle_text.as_bytes());
            for value in [&face.power, &face.toughness, &face.loyalty, &face.defense] {
                hash_option_string(&mut hash, value.as_deref());
            }
            hash_option_strings(&mut hash, face.colors.as_deref());
            hash_option_strings(&mut hash, face.color_indicator.as_deref());
            hash_option_strings(&mut hash, face.produced_mana.as_deref());
            splice::hash(&mut hash, &face.splice);
            if let Some(mutate) = &face.mutate {
                hash.tag(0xF9);
                hash_mana_source_symbols(&mut hash, &mutate.mana_cost);
                hash.bool(mutate.from_graveyard);
            }
        }
        let bodies = self
            .tokens
            .iter()
            .filter(|token| !token.abilities.is_empty())
            .collect::<Vec<_>>();
        if !bodies.is_empty() {
            hash.tag(1);
            hash_len(&mut hash, bodies.len());
            for token in bodies {
                program::hash_token_spec(
                    &mut hash,
                    &crate::ResolutionNumberExpression::Constant(1),
                    &token.spec,
                );
                hash_len(&mut hash, token.abilities.len());
                for ability in &token.abilities {
                    hash.bytes(&ability.evidence_hash().0);
                }
            }
        }
        if !self.emblems.is_empty() {
            hash.bytes(b"emblem-programs");
            hash_len(&mut hash, self.emblems.len());
            for ((face, ordinal), abilities) in &self.emblems {
                hash.u32(*face);
                hash.u32(*ordinal);
                hash_len(&mut hash, abilities.len());
                for ability in abilities {
                    hash.bytes(&ability.evidence_hash().0);
                }
            }
        }
        hash.finish()
    }
}

impl CompiledAbility {
    #[must_use]
    pub fn evidence_hash(&self) -> Hash256 {
        let mut hash = CanonicalHasher::new(b"vizier-compiled-ability-evidence-v2");
        hash.u32(self.face_index);
        hash.u32(self.ordinal);
        hash.bool(self.intrinsic);
        if self.solved {
            hash.tag(8);
            hash.bool(true);
        }
        if let Some(level) = self.class_level {
            hash.tag(6);
            hash.u32(level);
        }
        if let Some((minimum, maximum)) = self.level_range {
            hash.tag(7);
            hash.u32(minimum);
            hash.bool(maximum.is_some());
            if let Some(maximum) = maximum {
                hash.u32(maximum);
            }
        }
        hash.bytes(self.source.as_bytes());
        hash.bytes(self.syntax_form.as_bytes());
        hash.bytes(self.mechanic_id.as_bytes());
        if let Some(link) = self.link {
            hash.tag(2);
            hash.u32(link.group);
            hash_ability_link_role(&mut hash, link.role);
        }
        hash_ability_spec(&mut hash, &self.spec);
        hash_programs(&mut hash, std::slice::from_ref(&self.program));
        if let Some(condition) = &self.condition_program {
            hash.tag(3);
            hash_programs(&mut hash, std::slice::from_ref(condition));
        }
        if let Some(value) = &self.static_value {
            hash.tag(19);
            hash_programs(&mut hash, std::slice::from_ref(&value.program));
            hash.u32(u32::from(value.register));
        }
        if let Some(predicate) = &self.activation_mana_colors_among {
            hash.tag(21);
            target_spec::hash_target_spec_predicate(&mut hash, predicate);
        }
        if let Some(adjustment) = &self.activation_cost_adjustment {
            hash.tag(18);
            hash_programs(&mut hash, std::slice::from_ref(&adjustment.program));
            match adjustment.count {
                vizier_content_magic::ActivationCostCount::Condition => hash.tag(1),
                vizier_content_magic::ActivationCostCount::Register(register) => {
                    hash.tag(2);
                    hash.u32(u32::from(register));
                }
                vizier_content_magic::ActivationCostCount::OfTarget(number) => {
                    hash.tag(3);
                    match number {
                        vizier_content_magic::ActivationTargetNumber::Power => hash.tag(1),
                        vizier_content_magic::ActivationTargetNumber::ColorCount => hash.tag(2),
                        vizier_content_magic::ActivationTargetNumber::Counters(counter) => {
                            hash.tag(3);
                            hash.tag(counter.tag());
                        }
                    }
                }
            }
            hash.u32(adjustment.per);
            hash.tag(match adjustment.direction {
                vizier_content_magic::ActivationCostDirection::Increase => 1,
                vizier_content_magic::ActivationCostDirection::Reduction => 2,
            });
        }
        if let Some(program) = &self.payment_preparation_program {
            hash.tag(4);
            hash_programs(&mut hash, std::slice::from_ref(program));
        }
        if let Some(program) = &self.payment_alternate_program {
            hash.tag(5);
            hash_programs(&mut hash, std::slice::from_ref(program));
        }
        if let Some(program) = &self.event_body {
            hash.tag(22);
            hash_programs(&mut hash, std::slice::from_ref(program));
        }
        if !self.continuous_programs.is_empty() {
            hash.tag(1);
            hash_programs(&mut hash, &self.continuous_programs);
        }
        if !self.tokens.is_empty() {
            hash.tag(9);
            hash_len(&mut hash, self.tokens.len());
            for token in &self.tokens {
                program::hash_token_entry(&mut hash, token);
                program::hash_token_definition(&mut hash, token);
            }
        }
        if let Some(selector) = &self.static_selector {
            hash.tag(12);
            hash_static_selector(&mut hash, selector);
            hash.bool(selector.color_negated);
            hash.bool(self.static_condition.is_some());
            if let Some(condition) = &self.static_condition {
                program::hash_effect_condition(&mut hash, condition);
            }
            hash_len(&mut hash, self.keywords.len());
            for keyword in &self.keywords {
                hash.bytes(keyword.oracle_name().as_bytes());
            }
        }
        if self.trigger_optional {
            hash.tag(11);
            hash.bool(true);
        }
        if self.uses_attached_object {
            hash.tag(14);
            hash.bool(true);
        }
        for name in &self.named_conjure {
            hash.tag(17);
            hash.bytes(name.as_bytes());
        }
        if self.rampage {
            hash.tag(13);
            hash.bool(true);
        }
        if let Some(subtype) = &self.entry_subtype {
            hash.tag(16);
            hash.bytes(subtype.as_bytes());
        }
        if let Some(payment) = &self.payment_capture {
            hash.tag(15);
            payment.hash_operand(&mut hash);
        }
        if let Some(captures) = &self.trigger_captures {
            hash.tag(10);
            hash_len(&mut hash, captures.len());
            for capture in captures {
                trigger_captures::hash(&mut hash, *capture);
            }
        }
        hash_len(&mut hash, self.modes.len());
        for mode in &self.modes {
            hash.u32(mode.ordinal);
            if !mode.continuous_programs.is_empty() {
                hash.tag(1);
                hash_programs(&mut hash, &mode.continuous_programs);
            }
            hash_programs(&mut hash, std::slice::from_ref(&mode.program));
            hash.u64(mode.verification.worst_case_work);
            hash_usize(&mut hash, mode.verification.register_count);
            hash_usize(&mut hash, mode.verification.continuation_count);
        }
        hash.u64(self.verification.worst_case_work);
        hash_usize(&mut hash, self.verification.register_count);
        hash_usize(&mut hash, self.verification.continuation_count);
        hash.finish()
    }
}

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

fn hash_strings(hash: &mut CanonicalHasher, values: &[String]) {
    hash_len(hash, values.len());
    for value in values {
        hash.bytes(value.as_bytes());
    }
}

fn hash_mana_source_symbols(hash: &mut CanonicalHasher, mana: &crate::ManaCostExpr) {
    hash_len(hash, mana.symbols.len());
    for symbol in &mana.symbols {
        let printed = crate::mana_symbol_text(symbol);
        hash.bytes(&printed.as_bytes()[1..printed.len() - 1]);
    }
}

fn hash_option_strings(hash: &mut CanonicalHasher, values: Option<&[String]>) {
    match values {
        Some(values) => {
            hash.bool(true);
            hash_strings(hash, values);
        }
        None => hash.bool(false),
    }
}

fn hash_usize(hash: &mut CanonicalHasher, value: usize) {
    hash.u64(value.try_into().expect("supported usize fits u64"));
}

fn hash_option_string(hash: &mut CanonicalHasher, value: Option<&str>) {
    match value {
        Some(value) => {
            hash.bool(true);
            hash.bytes(value.as_bytes());
        }
        None => hash.bool(false),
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

fn hash_mana_color(hash: &mut CanonicalHasher, value: ManaColor) {
    hash.tag(match value {
        ManaColor::White => 1,
        ManaColor::Blue => 2,
        ManaColor::Black => 3,
        ManaColor::Red => 4,
        ManaColor::Green => 5,
        ManaColor::Colorless => 6,
    });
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

fn hash_len(hash: &mut CanonicalHasher, length: usize) {
    hash.u64(u64::try_from(length).expect("collection length must fit u64"));
}
