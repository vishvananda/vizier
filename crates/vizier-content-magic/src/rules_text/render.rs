#[path = "render_attachment_event.rs"]
mod attachment_event;
#[path = "render_emblem.rs"]
mod emblem;
#[path = "fuse_render.rs"]
mod fuse_render;
#[path = "named_token_render.rs"]
pub(super) mod named_token_render;
#[path = "render_prowl_rider.rs"]
mod prowl_rider;
#[path = "spell_cantrip_render.rs"]
pub(in crate::rules_text) mod spell_cantrip_render;
#[path = "spell_optional_equipment_render.rs"]
mod spell_optional_equipment_render;
#[path = "spell_surveil_render.rs"]
mod spell_surveil_render;
#[path = "spell_temporary_pump_token_render.rs"]
pub(in crate::rules_text) mod temporary_pump_token_render;
use super::decode::ProgramDecoder;
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, object_subject, target_phrase,
};
use super::power_destroy_rider_render::{DESTROY_THEN_INVESTIGATE, render_investigate};
use super::token::{
    CurrentRulesTextError, CurrentRulesTextReport, ReminderPolicy, RulesTextBlock,
    RulesTextBlockSource, RulesTextError, RulesTextErrorKind, RulesTextRenderReport,
    RulesTextSubstitution, RulesTextToken,
};
use super::vocabulary::casting_restriction_text;
use super::{CanonicalAbility, OracleTextSidecar};
use crate::{
    AbilityDefId, AbilityDefinition, AbilityKind, AbilitySource, AbilityTrait, CardDefId,
    DefinitionCatalog, ManaSymbol,
};
#[path = "adventure_render.rs"]
mod adventure_render;
#[path = "afflict_render.rs"]
mod afflict_render;
#[path = "amass_composed_render.rs"]
mod amass_composed_render;
#[path = "amass_render.rs"]
mod amass_render;
#[path = "annihilator_render.rs"]
mod annihilator_render;
#[path = "trigger_attached_blocked_power_damage_render.rs"]
mod attached_blocked_power_damage_render;
#[path = "trigger_attached_combat_sacrifice_render.rs"]
mod attached_combat_sacrifice_render;
#[path = "trigger_attached_damage_render.rs"]
mod attached_damage;
#[path = "trigger_attached_damage_sacrifice_render.rs"]
mod attached_damage_sacrifice_render;
#[path = "trigger_attached_entry_power_damage_render.rs"]
mod attached_entry_power_damage_render;
#[path = "trigger_attached_event_render.rs"]
mod attached_event_render;
#[path = "attached_granted_render.rs"]
mod attached_granted_render;
#[path = "render_attachment_grant.rs"]
mod attachment_grant;
#[path = "render_aura.rs"]
mod aura_render;
#[path = "backup_keyword_order.rs"]
mod backup_keyword_order;
#[path = "battle_cry_render.rs"]
mod battle_cry_render;
#[path = "bestow_order.rs"]
mod bestow_order;
#[path = "bushido_render.rs"]
mod bushido_render;
#[path = "render_buyback.rs"]
mod buyback;
#[path = "render_buyback_convoke_order.rs"]
mod buyback_convoke_order;
#[path = "cipher_render.rs"]
mod cipher;
#[path = "compound_protection_render.rs"]
mod compound_protection;
#[path = "render_context.rs"]
mod context;
#[path = "render_contract_blocks.rs"]
mod contract_blocks;
#[path = "count_mana_render.rs"]
mod count_mana;
#[path = "render_count_words.rs"]
mod count_words;
#[path = "render_counter_ability_tail.rs"]
mod counter_ability_tail;
#[path = "render_counter_source_trigger.rs"]
mod counter_source_trigger;
#[path = "render_coverage.rs"]
mod coverage;
#[path = "dethrone_render.rs"]
mod dethrone_render;
#[path = "dungeon_render.rs"]
mod dungeon;
#[path = "render_effect_dispatch.rs"]
mod effect_dispatch;
#[path = "evolve_render.rs"]
mod evolve_render;
#[path = "exalted_render.rs"]
mod exalted_render;
#[path = "exploit_payoff_render.rs"]
mod exploit_payoff_render;
#[path = "exploit_render.rs"]
mod exploit_render;
#[path = "extort_render.rs"]
mod extort_render;
#[path = "render_face_entry.rs"]
mod face_entry;
#[path = "firebending_render.rs"]
mod firebending_render;
#[path = "fixed_mana_render.rs"]
mod fixed_mana_render;
#[path = "flanking_render.rs"]
mod flanking_render;
#[path = "render_gift.rs"]
mod gift;
#[path = "increment_render.rs"]
mod increment_render;
#[path = "ingest_render.rs"]
mod ingest_render;
#[path = "linked_exile_delayed_render.rs"]
mod linked_exile_delayed_render;
#[path = "melee_render.rs"]
mod melee_render;
#[path = "provoke_render.rs"]
mod provoke_render;
#[path = "selected_exile_return_render.rs"]
mod selected_exile_return_render;
#[path = "render_trigger_contract_dispatch.rs"]
mod trigger_contract_dispatch;
#[path = "vivid_render.rs"]
mod vivid;
#[cfg(test)]
pub(crate) use gift::tests::gift_text_retains_the_parameter_and_delivery_boundary;
#[path = "enlist_render.rs"]
mod enlist_render;
#[path = "render_group.rs"]
mod group;
#[path = "render_integrated_effect.rs"]
mod integrated_effect;
#[path = "render_keyword_blocks.rs"]
mod keyword_blocks;
#[path = "render_keyword_reminder.rs"]
mod keyword_reminder;
#[path = "render_kicker.rs"]
mod kicker;
#[path = "kicker_render.rs"]
mod kicker_render;
#[path = "land_mana_render.rs"]
mod land_mana_render;
#[path = "render_life_draw.rs"]
mod life_draw;
#[path = "render_life_loss.rs"]
pub(super) mod life_loss;
#[path = "render_mana_abilities.rs"]
mod mana_abilities;
#[path = "mentor_render.rs"]
mod mentor_render;
#[path = "mobilize_render.rs"]
mod mobilize_render;
#[path = "multikicker_render.rs"]
mod multikicker_render;
#[path = "myriad_render.rs"]
mod myriad_render;
#[path = "persist_render.rs"]
pub(super) mod persist_render;
#[path = "prowess_group_render.rs"]
mod prowess_group_render;
#[path = "prowess_render.rs"]
mod prowess_render;
pub use prowess_render::is_prowess_keyword;
#[path = "activated_copy_token_render.rs"]
mod activated_copy_token_render;
#[path = "casualty_render.rs"]
mod casualty_render;
#[path = "conspire_grant_render.rs"]
pub(super) mod conspire_grant_render;
#[path = "conspire_render.rs"]
mod conspire_render;
#[path = "rampage_render.rs"]
mod rampage_render;
#[path = "render_prevention.rs"]
mod render_prevention;
#[path = "renown_render.rs"]
mod renown_render;
#[path = "replicate_render.rs"]
mod replicate_render;
#[path = "render_resolution.rs"]
pub(in crate::rules_text) mod resolution;
#[path = "soulbond_render.rs"]
pub(super) mod soulbond_render;
#[path = "soulshift_render.rs"]
mod soulshift_render;
#[path = "render_source_name.rs"]
mod source_name;
#[path = "source_shroud_render.rs"]
mod source_shroud_render;
#[path = "render_split_second_order.rs"]
mod split_second_order;
#[path = "storm_render.rs"]
mod storm_render;
#[path = "strive_render.rs"]
mod strive_render;
#[path = "render_subtype_grant.rs"]
mod subtype_grant_render;
#[path = "render_tap_state_draw.rs"]
mod tap_state_draw;
#[path = "token_copy_exception_render.rs"]
mod token_copy_exception_render;
#[path = "training_render.rs"]
mod training_render;
#[path = "undying_render.rs"]
mod undying_render;
pub use coverage::validate_rules_text_coverage;
pub struct RulesTextRenderer<'a> {
    catalog: &'a DefinitionCatalog,
    reminder_policy: ReminderPolicy,
    source: Option<&'a OracleTextSidecar>,
    render_budget: std::cell::Cell<usize>,
    shared_budget: Option<&'a std::cell::Cell<usize>>,
    token_depth: u8,
    cantrip_catalog: std::cell::RefCell<Option<DefinitionCatalog>>,
}
impl<'a> RulesTextRenderer<'a> {
    #[must_use]
    pub const fn new(catalog: &'a DefinitionCatalog, reminder_policy: ReminderPolicy) -> Self {
        Self {
            catalog,
            reminder_policy,
            source: None,
            render_budget: std::cell::Cell::new(0),
            shared_budget: None,
            token_depth: 0,
            cantrip_catalog: std::cell::RefCell::new(None),
        }
    }
    #[must_use]
    pub fn render_current(
        &self,
        effective_name: crate::CardNameId,
        abilities: &[AbilityDefId],
        keywords: &[crate::KeywordAbilityId],
        substitutions: &[RulesTextSubstitution],
    ) -> CurrentRulesTextReport {
        self.begin_render();
        if let Some(report) =
            self.render_current_fused(effective_name, abilities, keywords, substitutions)
        {
            return report;
        }
        if let Some(report) =
            self.render_current_dungeon(effective_name, abilities, keywords, substitutions)
        {
            return report;
        }
        self.render_current_ordinary(effective_name, abilities, keywords, substitutions)
    }

    fn append_current_block(
        &self,
        rendered: Result<RulesTextBlock, RulesTextErrorKind>,
        ability: AbilityDefId,
        effective_name: crate::CardNameId,
        substitutions: &[RulesTextSubstitution],
        report: &mut CurrentRulesTextReport,
    ) {
        let rewritten = rendered.and_then(|mut block| {
            self.apply_current_words(&mut block, effective_name, substitutions)?;
            Ok(block)
        });
        match rewritten {
            Ok(block) => report.blocks.push(block),
            Err(kind) => report.errors.push(CurrentRulesTextError {
                ability: Some(ability),
                kind,
            }),
        }
    }
    fn apply_current_words(
        &self,
        block: &mut RulesTextBlock,
        effective_name: crate::CardNameId,
        substitutions: &[RulesTextSubstitution],
    ) -> Result<(), RulesTextErrorKind> {
        for index in 0..block.tokens.len() {
            let token = &mut block.tokens[index];
            source_name::rewrite_self_reference(token, effective_name);
            let mut respelled = false;
            for substitution in substitutions {
                respelled |= self.apply_substitution(token, *substitution)?;
            }
            if respelled {
                super::display::agree_article(&mut block.tokens, index);
            }
        }
        Ok(())
    }
    fn interleave_current(
        &self,
        abilities: &[AbilityDefId],
        keywords: &[crate::KeywordAbilityId],
        effective_name: crate::CardNameId,
        substitutions: &[RulesTextSubstitution],
        report: &mut CurrentRulesTextReport,
    ) -> bool {
        let Some(first) = abilities.first().and_then(|id| self.catalog.ability(*id)) else {
            return false;
        };
        let crate::AbilityOwner::Face(face_id) = first.owner else {
            return false;
        };
        let Some(face) = self.catalog.face(face_id) else {
            return false;
        };
        if !abilities.iter().all(|id| face.abilities.contains(id)) {
            return false;
        }
        let Some(groups) = super::render_keyword_interleave::groups(
            self.catalog,
            abilities,
            &face.keywords,
            &face.keyword_ordinals,
            keywords,
        ) else {
            return false;
        };
        let mut keyword_blocks = Vec::new();
        for (ordinal, group) in groups {
            for mut block in self.render_keywords(&group) {
                if self
                    .apply_current_words(&mut block, effective_name, substitutions)
                    .is_err()
                {
                    return false;
                }
                keyword_blocks.push((ordinal, block));
            }
        }
        let mut blocks = report
            .blocks
            .iter()
            .filter(|block| !matches!(block.source, RulesTextBlockSource::IntrinsicKeywords(_)))
            .cloned()
            .collect();
        if !super::render_keyword_interleave::interleave(
            self.catalog,
            &mut blocks,
            0,
            keyword_blocks,
        ) {
            return false;
        }
        report.blocks = blocks;
        true
    }
    /// Apply one substitution to a token, and report whether it respelled
    /// a display word.
    fn apply_substitution(
        &self,
        token: &mut RulesTextToken,
        substitution: RulesTextSubstitution,
    ) -> Result<bool, RulesTextErrorKind> {
        match (token, substitution) {
            (RulesTextToken::Word(word), substitution) => {
                return self.substitute_word(word, substitution);
            }
            (RulesTextToken::Color(color, _), RulesTextSubstitution::Color { from, to })
                if *color == from =>
            {
                *color = to;
            }
            (
                RulesTextToken::Subtype(subtype, _),
                RulesTextSubstitution::BasicLandType { from, to },
            ) => {
                let entry = self.catalog.registries.subtypes.get(*subtype).ok_or(
                    RulesTextErrorKind::MissingSemanticToken(super::SemanticTokenKind::Subtype),
                )?;
                if entry.external_id == from.oracle_name() {
                    *subtype = self
                        .catalog
                        .registries
                        .subtypes
                        .id_for(to.oracle_name())
                        .ok_or(RulesTextErrorKind::MissingSemanticToken(
                            super::SemanticTokenKind::Subtype,
                        ))?;
                }
            }
            (
                RulesTextToken::Keyword(keyword, _),
                RulesTextSubstitution::BasicLandType { from, to },
            ) => {
                let entry = self.catalog.registries.keywords.get(*keyword).ok_or(
                    RulesTextErrorKind::MissingSemanticToken(super::SemanticTokenKind::Keyword),
                )?;
                let from_walk = format!("{}walk", from.oracle_name());
                if entry.external_id.eq_ignore_ascii_case(&from_walk) {
                    let to_walk = format!("{}walk", to.oracle_name());
                    *keyword = self.catalog.registries.keywords.id_for(&to_walk).ok_or(
                        RulesTextErrorKind::MissingSemanticToken(super::SemanticTokenKind::Keyword),
                    )?;
                }
            }
            _ => {}
        }
        Ok(false)
    }
    fn substitute_word(
        &self,
        word: &mut super::DisplayWord,
        substitution: RulesTextSubstitution,
    ) -> Result<bool, RulesTextErrorKind> {
        use super::DisplayWordValue;
        let missing = RulesTextErrorKind::MissingSemanticToken;
        let (value, spelling) = match (word.value, substitution) {
            (DisplayWordValue::Color(color), RulesTextSubstitution::Color { from, to })
                if color == from =>
            {
                (
                    DisplayWordValue::Color(to),
                    super::display::color_spelling(to, word.form),
                )
            }
            (
                DisplayWordValue::Subtype(subtype),
                RulesTextSubstitution::BasicLandType { from, to },
            ) => {
                let entry = self
                    .catalog
                    .registries
                    .subtypes
                    .get(subtype)
                    .ok_or(missing(super::SemanticTokenKind::Subtype))?;
                if entry.external_id != from.oracle_name() {
                    return Ok(false);
                }
                let id = self
                    .catalog
                    .registries
                    .subtypes
                    .id_for(to.oracle_name())
                    .ok_or(missing(super::SemanticTokenKind::Subtype))?;
                (
                    DisplayWordValue::Subtype(id),
                    super::display::basic_land_type_spelling(to, word.form),
                )
            }
            (
                DisplayWordValue::Color(_),
                RulesTextSubstitution::Color { .. } | RulesTextSubstitution::BasicLandType { .. },
            )
            | (DisplayWordValue::Subtype(_), RulesTextSubstitution::Color { .. }) => {
                return Ok(false);
            }
        };
        let kind = match value {
            DisplayWordValue::Color(_) => super::SemanticTokenKind::Color,
            DisplayWordValue::Subtype(_) => super::SemanticTokenKind::Subtype,
        };
        super::display::respell(word, value, spelling.ok_or(missing(kind))?);
        Ok(true)
    }
    fn is_intrinsic_keyword(&self, id: crate::KeywordAbilityId) -> bool {
        super::render_keyword_order::is_intrinsic_keyword(self.catalog, id)
    }

    fn render_face_abilities(
        &self,
        card_id: CardDefId,
        face: AbilitySource<'_>,
        report: &mut RulesTextRenderReport,
    ) {
        let first_block = report.blocks.len();
        let land_mana = self.land_mana_abilities(face);
        let mut grouped_composites = Vec::new();
        for ability_id in face.abilities {
            if grouped_composites.contains(ability_id) {
                continue;
            }
            if land_mana.contains(ability_id) {
                if land_mana.first() == Some(ability_id) {
                    match land_mana_render::render_group(self, face, &land_mana) {
                        Ok(block) => report.blocks.push(block),
                        Err(error) => report.errors.push(RulesTextError {
                            card: card_id,
                            ability: Some(*ability_id),
                            mechanic: Some("mana.add_one".to_owned()),
                            kind: error,
                        }),
                    }
                }
                continue;
            }
            let Some(ability) = self.catalog.ability(*ability_id) else {
                report.errors.push(RulesTextError {
                    card: card_id,
                    ability: Some(*ability_id),
                    mechanic: None,
                    kind: RulesTextErrorKind::MissingAbility,
                });
                continue;
            };
            if self.is_embedded_companion(face, ability) {
                continue;
            }
            if let Some(group) = self.composite_group(ability, face.abilities, &grouped_composites)
            {
                grouped_composites.extend(group.iter().copied());
                match self.render_ability_group(&group) {
                    Ok(block) => report.blocks.push(block),
                    Err(error) => report.errors.push(RulesTextError {
                        card: card_id,
                        ability: Some(ability.id),
                        mechanic: self.mechanic_name(ability).map(str::to_owned),
                        kind: error,
                    }),
                }
                continue;
            }
            match self.render_ability(ability) {
                Ok(block) => report.blocks.push(block),
                Err(error) => report.errors.push(RulesTextError {
                    card: card_id,
                    ability: Some(ability.id),
                    mechanic: self.mechanic_name(ability).map(str::to_owned),
                    kind: error,
                }),
            }
        }
        source_name::rewrite_face_blocks(&mut report.blocks[first_block..], face.name);
    }

    fn composite_group(
        &self,
        ability: &AbilityDefinition,
        candidates: &[AbilityDefId],
        rendered_composites: &[AbilityDefId],
    ) -> Option<Vec<AbilityDefId>> {
        if let Some(group) =
            super::artifact_animation_render::composite_group(self.catalog, ability, candidates)
        {
            return Some(group);
        }
        if let Some(group) =
            super::linked_exile_payment_render::composite_group(self.catalog, ability, candidates)
        {
            return Some(group);
        }
        if let Some(group) =
            super::reconfigure_render::composite_group(self.catalog, ability, candidates)
        {
            return Some(group);
        }
        if let Some(companion) = super::decayed_render::companion(self.catalog, ability, candidates)
        {
            return Some(vec![ability.id, companion]);
        }
        let mut same_source_clause = Vec::new();
        for candidate in candidates.iter().copied() {
            if !rendered_composites.contains(&candidate)
                && !same_source_clause.contains(&candidate)
                && self.catalog.ability(candidate).is_some_and(|definition| {
                    definition.owner == ability.owner && definition.ordinal == ability.ordinal
                })
            {
                same_source_clause.push(candidate);
            }
        }
        if same_source_clause.len() > 1 {
            return Some(same_source_clause);
        }
        if self.mechanic_name(ability) != Some("zone.reanimate_attached_creature_card") {
            return None;
        }
        let companion = candidates.iter().copied().find(|candidate| {
            self.catalog.ability(*candidate).is_some_and(|definition| {
                definition.owner == ability.owner
                    && self.mechanic_name(definition)
                        == Some("zone.sacrifice_linked_animated_creature")
            })
        })?;
        Some(vec![ability.id, companion])
    }

    pub(super) fn render_primary_ability_effects(
        &self,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        if let Some(rendered) = super::cost_only_render::with_cost(self, self.catalog, ability) {
            return rendered;
        }
        self.charge_ability()?;
        let canonical = CanonicalAbility::from(ability);
        let mechanic = self
            .mechanic_name(ability)
            .ok_or(RulesTextErrorKind::MissingMechanic)?;
        if let Some(definition) = ability.emblem_definition {
            return self.render_emblem_creation(ability, definition);
        }
        if mechanic == "life.any_draw_controller_loss" {
            return self.render_any_draw_life_loss(ability);
        }
        if let Some(rendered) = self.render_keyword_ability(&canonical, ability, mechanic) {
            return rendered;
        }
        if matches!(
            mechanic,
            "trigger.source_exploits_creature" | "trigger.other_controlled_creature_dies_counter"
        ) {
            return self.render_action(&canonical, ability, exploit_payoff_render::render);
        }
        if mechanic == "continuous.chosen_type_power_toughness_until_end_of_turn" {
            return self.render_action(&canonical, ability, super::chosen_type_pump_render::render);
        }
        if mechanic == "keyword.exploit" {
            return self.render_action(&canonical, ability, exploit_render::render);
        }
        if mechanic == "keyword.persist" {
            return self.render_action(&canonical, ability, persist_render::render);
        }
        if mechanic == "keyword.soulbond" {
            return self.render_soulbond(&canonical, ability);
        }
        if mechanic == "keyword.undying" {
            let face = self
                .ability_source(ability.owner)
                .ok_or(RulesTextErrorKind::MissingFace)?;
            return Ok(RulesTextBlock {
                source: RulesTextBlockSource::Ability(ability.id),
                tokens: undying_render::render(self.catalog, face, ability, self.reminder_policy)?,
            });
        }
        if mechanic == "keyword.soulshift" {
            return self.render_action(&canonical, ability, soulshift_render::render);
        }
        if mechanic == "keyword.flanking" {
            return self.render_flanking(&canonical, ability);
        }
        if matches!(
            mechanic,
            "casting.plot" | "casting.plot_library" | "trigger.plotted_damage"
        ) {
            let face = self
                .ability_source(ability.owner)
                .ok_or(RulesTextErrorKind::MissingFace)?;
            return Ok(RulesTextBlock {
                source: RulesTextBlockSource::Ability(canonical.id),
                tokens: super::plot_render::render(
                    self.catalog,
                    face,
                    ability,
                    mechanic,
                    self.reminder_policy == ReminderPolicy::Standard,
                )?,
            });
        }
        if matches!(mechanic, "object.saddle" | "object.saddle.reminder") {
            return Ok(RulesTextBlock {
                source: RulesTextBlockSource::Ability(ability.id),
                tokens: super::saddle_render::render(self.catalog, ability)?,
            });
        }
        if mechanic == "combat.ninjutsu" {
            return self.render_ninjutsu(&canonical, ability);
        }
        if mechanic == "keyword.casualty"
            && !matches!(
                ability.trigger.as_ref().map(|t| t.captures.as_slice()),
                Some([crate::TriggerCapture::ReplicatePayments(_)])
            )
        {
            return self.render_casualty(&canonical, ability);
        }
        if mechanic == "keyword.storm" {
            return self.render_storm(&canonical, ability);
        }
        if mechanic == "craft.return_transformed" {
            return Ok(RulesTextBlock {
                source: RulesTextBlockSource::Ability(ability.id),
                tokens: super::craft_render::render(
                    self.catalog,
                    ability,
                    self.reminder_policy == ReminderPolicy::Standard,
                )?,
            });
        }
        if let Some(renderer) = count_words::renderer(mechanic) {
            return self.render_action(&canonical, ability, renderer);
        }
        if mechanic == "craft.colors_mana" {
            return self.render_action(&canonical, ability, super::craft_render::mana);
        }
        if mechanic == "keyword.conspire" {
            return self.render_conspire(&canonical, ability);
        }
        if mechanic == "keyword.replicate" {
            return self.render_replicate(&canonical, ability);
        }
        if mechanic == "card_flow.embalm" {
            return self.render_embalm(&canonical, ability);
        }
        if mechanic == "keyword.scavenge" {
            return self.render_scavenge(&canonical, ability);
        }
        if mechanic == "card_flow.eternalize" {
            let face = self
                .ability_source(ability.owner)
                .ok_or(RulesTextErrorKind::MissingFace)?;
            return Ok(RulesTextBlock {
                source: RulesTextBlockSource::Ability(canonical.id),
                tokens: super::eternalize_render::render(
                    self.catalog,
                    face,
                    ability,
                    self.reminder_policy == ReminderPolicy::Standard,
                )?,
            });
        }
        if mechanic == "card_flow.unearth" {
            return self.render_unearth(&canonical, ability);
        }
        if mechanic == "echo.pay_or_sacrifice" {
            return self.render_action(&canonical, ability, super::echo_render::render);
        }
        if mechanic == "keyword.rampage" || mechanic == "trigger.rampage" {
            return self.render_rampage(&canonical, ability);
        }
        if mechanic == "continuous.grant_first_strike_and_rampage_until_end_of_turn" {
            return self.render_rampage_spell(&canonical, ability);
        }
        if mechanic == "keyword.station" || mechanic.starts_with("station.") {
            return self.render_complex(&canonical, ability, mechanic);
        }
        if mechanic == "cost.object_mana_value_combination" {
            return self.render_complex(&canonical, ability, mechanic);
        }
        if matches!(
            mechanic,
            "spell.ordered_object_effects"
                | "activated.ordered_object_effects"
                | "trigger.attack_ordered_object_effects"
                | "trigger.entry_ordered_object_effects"
                | "counter.tap_target_on_entry"
        ) {
            return self.render_action(
                &canonical,
                ability,
                super::ordered_object_effects_render::render,
            );
        }
        if mechanic == "trigger.step_player_effects" {
            return self.render_action(
                &canonical,
                ability,
                super::step_player_events_render::render,
            );
        }
        if trigger_contract_dispatch::handles(mechanic) {
            return self.render_trigger_contract(&canonical, ability, mechanic);
        }
        if matches!(
            mechanic,
            "continuous.attached_aura_equipment_count"
                | "continuous.attached_enchantment_keyword"
                | "continuous.attached_enchantment_damage_prevention"
        ) {
            return self.render_static(&canonical, ability);
        }
        if let Some(rendered) = self.render_resolution_choice(&canonical, ability) {
            return rendered;
        }
        if canonical.kind == AbilityKind::Static {
            if let Ok(block) = self.render_static(&canonical, ability) {
                return Ok(block);
            }
            if let Ok(block) = self.render_static_restriction(&canonical, ability) {
                return Ok(block);
            }
            if let Ok(block) = self.render_static_auxiliary(&canonical, ability) {
                return Ok(block);
            }
        }
        if matches!(
            mechanic,
            "effects.schedule_controller_draw"
                | "life.gain_and_schedule_draw"
                | "continuous.grant_haste_and_untap_and_schedule_draw"
        ) {
            return self.render_action(&canonical, ability, super::schedule_draw_render::render);
        }
        if mechanic == "stack.counter_target_if_color" {
            let block = self.render_action(
                &canonical,
                ability,
                super::counter_conditional_render::render,
            )?;
            return super::counter_conditional_render::append_draw(self.catalog, ability, block);
        }
        if let Some(rendered) = self.render_special_ability(&canonical, ability) {
            return rendered;
        }
        if super::cost_only_render::handles_mechanic(mechanic)
            && ability
                .programs
                .resolution
                .and_then(|id| self.catalog.program(id))
                .is_some_and(|program| program.operations == [vizier_rules::Operation::Return])
        {
            return self.render_action(&canonical, ability, super::cost_only_render::render);
        }
        let mut block = self.render_effect_body(&canonical, ability, mechanic)?;
        if mechanic != "turn.combat_block_cant_attack_next_turn" {
            super::schedule_draw_render::append_to_rendered(
                self.catalog,
                ability,
                &mut block.tokens,
            )?;
        }
        self.append_attached_tap_limit(ability, &mut block)?;
        Ok(block)
    }
    fn append_attached_tap_limit(
        &self,
        ability: &AbilityDefinition,
        block: &mut RulesTextBlock,
    ) -> Result<(), RulesTextErrorKind> {
        if ability
            .additional_costs
            .contains(&crate::AdditionalCostDefinition::TapAttachedPermanent)
        {
            super::fragments::append_attached_tap_limit(
                self.catalog,
                self.ability_source(ability.owner)
                    .ok_or(RulesTextErrorKind::MissingFace)?,
                ability,
                &mut block.tokens,
            )?;
        }
        Ok(())
    }
    fn render_custom_ability(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        mechanic: &str,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        match mechanic {
            "trigger.combat_damage_return_creature_with_mutate" => {
                self.render_action(canonical, ability, super::mutate_render::render_return)
            }
            "upkeep.cumulative_payment"
            | "upkeep.cumulative_life_payment"
            | "upkeep.cumulative_sacrifice_land_payment" => self.render_action(
                canonical,
                ability,
                super::trigger_render::render_cumulative_upkeep,
            ),
            "choice.upkeep_land_type_landwalk" => self.render_action(
                canonical,
                ability,
                super::trigger_render::render_upkeep_basic_land_type_landwalk,
            ),
            "counter.music_and_granted_ability" => self.render_action(
                canonical,
                ability,
                super::trigger_render::render_music_counter_and_ability,
            ),
            "zone.return_grant_upkeep_exile" => self.render_action(
                canonical,
                ability,
                super::resolution_movement_render::render_return_with_upkeep_exile,
            ),
            _ => unreachable!("custom renderer called for {mechanic}"),
        }
    }

    fn render_special_ability(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Option<Result<RulesTextBlock, RulesTextErrorKind>> {
        let mechanic = self.mechanic_name(ability)?;
        Some(match mechanic {
            "permanent.granted_untap_activation_limit" => self.render_action(
                canonical,
                ability,
                super::schedule_draw_render::render_granted_untap,
            ),
            "continuous.attached_land_animation" => {
                self.render_action(canonical, ability, super::attached_animation_render::render)
            }
            "zone.choose_exile_until_end_step" => {
                self.render_action(canonical, ability, selected_exile_return_render::render)
            }
            "zone.linked_exile_group_until_next_end_step" => {
                self.render_action(canonical, ability, linked_exile_delayed_render::render)
            }
            "zone.return_attached_object_to_owners_hand" => self.render_action(
                canonical,
                ability,
                super::resolution_movement_render::render_attached_owner_hand,
            ),
            "keyword.job_select" => {
                self.render_action(canonical, ability, super::job_select_render::render)
            }
            "keyword.backup" => {
                self.render_action(canonical, ability, super::backup_render::render)
            }
            "zone.imprint_exile_artifact_card" => {
                self.render_action(canonical, ability, super::imprint_render::exile)
            }
            "casting.cascade" => {
                self.render_action(canonical, ability, super::cascade_render::render)
            }
            "casting.discover" => {
                self.render_action(canonical, ability, super::discover_render::render)
            }
            "connive.creature" => self.render_connive(canonical, ability),
            "connive.x_controlled_creatures" => {
                self.render_action(canonical, ability, super::connive_render::render_plan)
            }
            "continuous.attached_object_animation" => self
                .ability_source(ability.owner)
                .ok_or(RulesTextErrorKind::MissingFace)
                .and_then(|face| {
                    super::attached_object_animation_render::render(self.catalog, face, ability)
                        .map(|tokens| RulesTextBlock {
                            source: RulesTextBlockSource::Ability(canonical.id),
                            tokens,
                        })
                }),
            "continuous.gain_control_permanent" | "continuous.gain_control_while_source" => self
                .render_action(
                    canonical,
                    ability,
                    super::controller_render::render_gain_control_while_source,
                ),
            "continuous.gain_control_unless_opponent_pays_while_source" => self.render_action(
                canonical,
                ability,
                super::controller_render::render_gain_control_unless_opponent_pays_while_source,
            ),
            "continuous.gain_control_while_source_tapped" => self.render_action(
                canonical,
                ability,
                super::controller_render::render_gain_control_while_source_tapped,
            ),
            "zone.discard_exile" => self.render_action(
                canonical,
                ability,
                super::trigger_render::render_discard_exile,
            ),
            "trigger.controller_discards_source_pump" => self.render_action(
                canonical,
                ability,
                super::trigger_render::render_discard_source_modifier,
            ),
            "trigger.attached_damage_tokens" => self.render_action(
                canonical,
                ability,
                super::trigger_attached_damage_token_render::render,
            ),
            "trigger.attached_horror_return" => self.render_action(
                canonical,
                ability,
                super::trigger_attached_horror_return_render::render,
            ),
            "trigger.attached_return_token" => self.render_action(
                canonical,
                ability,
                super::trigger_attached_return_token_render::render,
            ),
            "trigger.attached_upkeep_copy_token" => self.render_action(
                canonical,
                ability,
                super::trigger_attached_copy_upkeep_render::render,
            ),
            "trigger.attached_source_optional_owner_hand_return" => self.render_action(
                canonical,
                ability,
                super::attached_source_return_render::render_attached_land_return,
            ),
            "trigger.attached_source_owner_hand_return" => self.render_action(
                canonical,
                ability,
                super::attached_source_return_render::render_attached_creature_return,
            ),
            "trigger.controlled_subtype_entry_return_source" => self.render_action(
                canonical,
                ability,
                super::trigger_owner_hand_render::render_controlled_subtype_entry,
            ),
            "trigger.attached_object_owner_hand_return" => self.render_action(
                canonical,
                ability,
                super::trigger_owner_hand_render::render_attached_land,
            ),
            "zone.source_aura_graveyard_return" => {
                self.render_action(canonical, ability, super::trigger_owner_hand_render::render)
            }
            "zone.source_death_exile" => self.render_action(
                canonical,
                ability,
                super::trigger_render::render_source_death_exile,
            ),
            "zone.exile_top_card_face_down_until_next_end_step" => self.render_action(
                canonical,
                ability,
                super::zone_render::render_top_library_card_face_down,
            ),
            "attack.requirement_unless_paid" => self.render_action(
                canonical,
                ability,
                super::action_render::render_attack_requirement_unless_paid,
            ),
            "continuous.global_keyword_removal" => self.render_action(
                canonical,
                ability,
                super::static_render::render_global_keyword_removal_until_end_of_turn,
            ),
            "combat.snow_landwalk_and_delayed_return" => self.render_action(
                canonical,
                ability,
                super::trigger_ice_combat_render::render_chosen_snow_landwalk_with_delayed_return,
            ),
            "zone.move_source_owner_hand"
            | "zone.simultaneous_exile"
            | "zone.return_source_to_battlefield"
            | "zone.return_exiled_cost_creature_conditional_counter" => self.render_action(
                canonical,
                ability,
                super::resolution_movement_render::render,
            ),
            "object.investigate_ordered_set_effects" => {
                self.render_action(canonical, ability, super::investigate_set_render::render)
            }
            "object.investigate_ordered_set_effects.reminder" => self.render_action(
                canonical,
                ability,
                super::investigate_set_render::render_with_reminder,
            ),
            "object.investigate_rider" => {
                self.render_action(canonical, ability, super::investigate_rider_render::render)
            }
            DESTROY_THEN_INVESTIGATE => self.render_action(canonical, ability, render_investigate),
            _ => return None,
        })
    }

    fn render_extended_ability(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        mechanic: &str,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        if self::attached_damage::supports(mechanic) {
            return self.render_action(canonical, ability, self::attached_damage::render);
        }
        if super::trigger_render::is_simple_trigger_mechanic(mechanic) {
            return self.render_action(
                canonical,
                ability,
                super::trigger_render::render_simple_trigger,
            );
        }
        if let Some(rendered) = self.render_integrated_effect(canonical, ability, mechanic) {
            return rendered;
        }
        if let Some(rendered) = self.render_life_mechanic(canonical, ability, mechanic) {
            return rendered;
        }
        if let Some(rendered) = self.render_attachment_event(canonical, ability, mechanic) {
            return rendered;
        }
        match mechanic {
            "damage.target_and_source_numeric" => self.render_action(
                canonical,
                ability,
                super::leg_capability_render::render_target_and_source_damage,
            ),
            "ante.target_may_pay_life_or_random_hand_exchange" => self.render_action(
                canonical,
                ability,
                super::leg_capability_render::render_target_pay_life_or_random_hand_exchange,
            ),
            "zone.destroy_then_damage_target_controller_mana_value" => self.render_action(
                canonical,
                ability,
                super::zone_render::render_destroy_then_damage_target_controller_by_mana_value,
            ),
            "zone.destroy_snow_land_then_damage" => {
                self.render_action(canonical, ability, super::snow_land_render::render_damage)
            }
            "zone.destroy_snow_land_then_life" => {
                self.render_action(canonical, ability, super::snow_land_render::render_life)
            }
            "zone.destroy_lands_unless_any_player_pays_life" => self.render_action(
                canonical,
                ability,
                super::zone_render::render_destroy_lands_unless_any_player_pays_life,
            ),
            "card_flow.draw_then_discard_chosen" => self.render_action(
                canonical,
                ability,
                super::numeric_render::render_draw_then_discard_chosen,
            ),
            "card_flow.random_discard_then_draw" => self.render_action(
                canonical,
                ability,
                super::misc_render::render_random_discard_then_draw,
            ),
            "card_flow.draw_reveal_discard_unless_types" => self.render_action(
                canonical,
                ability,
                super::numeric_render::render_draw_reveal_discard_unless_types,
            ),
            "mana.add_combination" => self.render_action(
                canonical,
                ability,
                super::modal_render::render_mana_combination,
            ),
            "trigger.resolution_optional_mana_payment" => {
                self.render_optional_payment_trigger(canonical, ability)
            }
            "trigger.resolution_optional_life_payment" => self.render_action(
                canonical,
                ability,
                super::trigger_render::render_optional_life_payment_trigger,
            ),
            "combat.first_strike_optional_payment" => self.render_action(
                canonical,
                ability,
                super::trigger_combat_relation_render::render,
            ),
            "trigger.resolution_optional_mana_payment_that_creature" => self.render_action(
                canonical,
                ability,
                super::trigger_render::render_optional_payment_trigger_that_creature,
            ),
            "trigger.attached_death_toughness_life_draw" => self.render_action(
                canonical,
                ability,
                super::trigger_attached_toughness_life_draw_render::render,
            ),
            "trigger.spell_cast_may_pay_chosen_discard"
            | "trigger.spell_cast_may_pay_draw"
            | "trigger.spell_cast_may_draw_unless_paid" => {
                self.render_spell_cast_trigger(canonical, ability, mechanic)
            }
            "trigger.attacker_unblocked_remove_from_combat" => self.render_action(
                canonical,
                ability,
                super::trigger_unblocked_render::render_unblocked_attacker_remove,
            ),
            "zone.schedule_reanimate_damaged_creature" => self.render_action(
                canonical,
                ability,
                super::schedule_trigger_render::render_reanimate_damaged_creature,
            ),
            "trigger.end_step_untapped_basic_land_damage" => self.render_action(
                canonical,
                ability,
                super::trigger_dynamic_render::render_end_step_untapped_land_damage,
            ),
            "trigger.end_of_combat_destroy_related_combat_objects" => self.render_action(
                canonical,
                ability,
                super::trigger_ice_combat_render::render_end_of_combat_destroy_related,
            ),
            "trigger.end_of_combat_paralyze_combat_objects" => self.render_action(
                canonical,
                ability,
                super::trigger_ice_combat_render::render_end_of_combat_paralyze_related,
            ),
            "combat.target_unblockable_destroy_target_end_of_combat" => self.render_action(
                canonical,
                ability,
                super::trigger_ice_combat_render::render_target_unblockable_destroy_target,
            ),
            "combat.target_unblockable_destroy_target_and_source_end_of_combat" => self.render_action(
                canonical,
                ability,
                super::trigger_ice_combat_render::render_target_unblockable_destroy_target_and_source,
            ),
            "combat.delayed_attacker_unblocked_power_damage" => self.render_action(
                canonical,
                ability,
                super::trigger_unblocked_render::render_delayed_unblocked_power_damage,
            ),
            "trigger.attached_tap_controller_damage_unless_paid"
            | "trigger.spell_cast_controller_damage_unless_paid" => self.render_action(
                canonical,
                ability,
                super::trigger_render::render_controller_damage_unless_payment,
            ),
            "trigger.attached_tap_modal_choice" => self.render_action(
                canonical,
                ability,
                super::trigger_modal_render::render_attached_tap_modal,
            ),
            "trigger.each_player_upkeep_damage_unless_paid" => self.render_action(
                canonical,
                ability,
                super::trigger_render::render_each_player_damage_unless_payment,
            ),
            "trigger.resolution_optional_target_and_source_untap" => {
                self.render_trigger_contract(canonical, ability, mechanic)
            }
            "turn.schedule_typed_effect" | "turn.schedule_cancellable_effect" => self
                .render_action(
                    canonical,
                    ability,
                    super::token_lifecycle_render::render_scheduled_effect,
                ),
            "turn.combat_block_cant_attack_next_turn" => self.render_action(
                canonical,
                ability,
                super::combat_restriction_render::render_combat_block_cant_attack_next_turn,
            ),
            "turn.schedule_related_combat_destroy" => self.render_action(
                canonical,
                ability,
                super::schedule_captured_render::render_related_combat_destroy,
            ),
            "trigger.delayed_combat_block_pump" => self.render_action(
                canonical,
                ability,
                super::schedule_trigger_render::render_delayed_combat_block_pump,
            ),
            "combat.delayed_related_keyword" => self.render_action(
                canonical,
                ability,
                super::trigger_combat_relation_render::render_beginning_combat_delayed_related_keyword,
            ),
            "modify.source_power_toughness_combat_subtype_eot"
            | "modify.source_power_toughness_combat_color_eot" => self.render_action(
                canonical,
                ability,
                super::trigger_combat_relation_render::render_combat_filtered_source_pump,
            ),
            "choice.extremal_permanent_destruction" => self.render_action(
                canonical,
                ability,
                super::trigger_render::render_extremal_destruction_trigger,
            ),
            _ => self.render_attachment_grant(canonical, ability, mechanic),
        }
    }

    fn render_extended_ability_rest(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
        mechanic: &str,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        match mechanic {
            "zone.destroy_all_then_damage_controllers_unless_paid" => self.render_action(
                canonical,
                ability,
                super::zone_render::render_destroy_all_then_damage_controllers_unless_paid,
            ),
            "continuous.gain_control_related_combat_objects_while_source" => self.render_action(
                canonical,
                ability,
                super::controller_render::render_gain_control_related_combat_objects_while_source,
            ),
            "mana.add_opponent_land_kind" | "mana.add_controller_land_kind" => {
                self.render_land_qualified_mana(canonical, ability)
            }
            "damage.target_protection_and_exile"
            | "continuous.target_pump_damage_history_and_exile" => {
                self.render_action(canonical, ability, super::schedule_captured_render::render)
            }
            "trigger.permanent_tap_or_nontap_activation_player_change" => self.render_action(
                canonical,
                ability,
                super::trigger_render::render_permanent_tap_or_nontap_activation_player_change,
            ),
            mechanic if super::prevention_render::is_prevention_mechanic(mechanic) => {
                self.render_prevention(canonical, ability)
            }
            "damage.variable_set_total_power_and_exile" => {
                self.render_action(canonical, ability, super::sacrificed_power_render::render)
            }
            "fight.source_entry" => {
                self.render_action(canonical, ability, super::fight_render::render)
            }
            "fight.target_pair" => {
                self.render_action(canonical, ability, super::fight_render::render_pair)
            }
            "fight.modifier_then_controlled_pair_explicit" => self.render_action(
                canonical,
                ability,
                super::fight_render::render_modified_pair_explicit,
            ),
            "fight.modifier_then_controlled_pair" => self.render_action(
                canonical,
                ability,
                super::fight_render::render_modified_pair,
            ),
            "fight.controlled_pair" => self.render_action(
                canonical,
                ability,
                super::fight_render::render_controlled_pair,
            ),
            "permanent.choose_tapped_state" => {
                self.render_action(canonical, ability, super::misc_render::render_tapped_choice)
            }
            mechanic if amass_render::supports(mechanic) => {
                self.render_action(canonical, ability, amass_render::render)
            }
            "object.create_token"
            | "object.create_token.landfall"
            | "object.create_token.constellation" => self.render_action(
                canonical,
                ability,
                super::misc_render::render_token_creation,
            ),
            "object.create_token.treasure_reminder" | "object.create_token.blood_reminder" => self
                .render_action(
                    canonical,
                    ability,
                    super::misc_draw_token_render::render_token_creation_with_treasure_reminder,
                ),
            "object.draw_then_create_token" => self.render_action(
                canonical,
                ability,
                super::misc_draw_token_render::render_draw_then_token_spell,
            ),
            "object.draw_then_create_token.treasure_reminder" => self.render_action(
                canonical,
                ability,
                super::misc_draw_token_render::render_draw_then_token_with_treasure_reminder,
            ),
            "object.create_food" => {
                self.render_action(canonical, ability, super::food_render::render_creation)
            }
            "object.create_food_after_destroy" => self.render_action(
                canonical,
                ability,
                super::food_render::render_destroy_then_create,
            ),
            "object.create_creature_token_after_destroy" => self.render_action(
                canonical,
                ability,
                super::food_render::render_destroy_then_create_creature_token,
            ),
            "object.create_food_trigger" => {
                self.render_action(canonical, ability, super::food_render::render_trigger)
            }
            "object.incubate" => {
                self.render_action(canonical, ability, super::incubate_render::render)
            }
            "object.investigate" => {
                self.render_action(canonical, ability, super::investigate_render::render)
            }
            "library.search_to_hand" | "library.search_target_exile" => {
                self.render_action(canonical, ability, super::misc_render::render_library)
            }
            "library.search_controller_exile" => self.render_action(
                canonical,
                ability,
                super::search_controller_exile_render::render,
            ),
            "library.target_hand_exchange_search" => self.render_action(
                canonical,
                ability,
                super::misc_render::render_target_hand_exchange_search,
            ),
            "card_flow.remember_linked_exile_payment" | "mana.restore_linked_exile_payment" => self
                .render_action(
                    canonical,
                    ability,
                    super::misc_render::render_linked_exile_mana,
                ),
            "library.search_subtype_to_battlefield" => self.render_action(
                canonical,
                ability,
                super::misc_render::render_library_search_to_battlefield,
            ),
            "library.search_basic_land_to_battlefield" => self.render_action(
                canonical,
                ability,
                super::library_search_render::render_basic_land_to_battlefield,
            ),
            "library.search_creature_to_hand"
            | "cost.additional_payment_and_library.search_creature" => self.render_action(
                canonical,
                ability,
                if mechanic == "cost.additional_payment_and_library.search_creature" {
                    super::misc_render::render_creature_library_search_with_sacrifice
                } else {
                    super::misc_render::render_creature_library_search
                },
            ),
            "library.upkeep_basic_land_search" => self.render_action(
                canonical,
                ability,
                super::typed_action_render::render_upkeep_basic_land_search,
            ),
            "hand.reset" | "hand.shuffle_reset" => {
                self.render_action(canonical, ability, super::misc_render::render_hand_reset)
            }
            "hand.shuffle_hand_then_draw" => self.render_action(
                canonical,
                ability,
                super::typed_action_render::render_hand_shuffle_then_draw,
            ),
            "mana.tap_target_for_mana_value" => self.render_action(
                canonical,
                ability,
                super::typed_action_render::render_tap_target_for_mana_value,
            ),
            "trigger.resolution_optional_draw" => self.render_action(
                canonical,
                ability,
                super::misc_render::render_optional_draw_trigger,
            ),
            "continuous.optional_gain_control_while_source" => self.render_action(
                canonical,
                ability,
                super::trigger_unblocked_render::render_unblocked_gain_control,
            ),
            "trigger.resolution_defending_player_optional_draw" => self.render_action(
                canonical,
                ability,
                super::misc_render::render_defending_player_optional_draw,
            ),
            "loss.rule_directed" => self.render_action(
                canonical,
                ability,
                super::misc_render::render_rule_loss_trigger,
            ),
            "life.entry_loss_equal_to_total" => self.render_action(
                canonical,
                ability,
                super::misc_render::render_entry_life_loss,
            ),
            "sacrifice.damage_amount_or_loss" => self.render_action(
                canonical,
                ability,
                super::misc_render::render_damage_sacrifice_or_loss,
            ),
            "zone.exile_and_life_gain" => self.render_action(
                canonical,
                ability,
                super::misc_render::render_exile_and_gain_life,
            ),
            "zone.exile_target_gain_life_fixed" => self.render_action(
                canonical,
                ability,
                super::misc_render::render_exile_target_gain_life_fixed,
            ),
            "zone.exile_target_if_source_tapped_untap_source" => self.render_action(
                canonical,
                ability,
                super::misc_render::render_tapped_exile_and_untap,
            ),
            "zone.linked_exile_group" => self.render_action(
                canonical,
                ability,
                super::misc_render::render_linked_exile_group,
            ),
            "zone.linked_exile_until_source_leaves" => self.render_action(
                canonical,
                ability,
                super::misc_render::render_linked_exile_until_source_leaves,
            ),
            "trigger.other_creature_entry_target_opponent_damage"
            | "trigger.other_villain_or_artifact_entry_target_opponent_damage"
            | "trigger.second_spell_target_opponent_damage" => self.render_action(
                canonical,
                ability,
                super::trigger_render::render_opponent_damage,
            ),
            "ward.counter_unless_paid" | "disguise.ward" => {
                self.render_action(canonical, ability, super::ward_render::render)
            }
            _ => self.render_attached_trigger(canonical, ability, mechanic),
        }
    }
}
include!("render_counter_ability.rs");
include!("render_action_tail.rs");
include!("render_trigger_contract_mechanics.rs");
include!("render_numeric_tail.rs");
include!("render_keyword_tail.rs");

include!("render_static_blocks.rs");

include!("render_attached_triggers.rs");

include!("render_current_ordinary.rs");
