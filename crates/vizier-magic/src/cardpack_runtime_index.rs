//! Precomputed in-memory catalog indexes used by hot rules queries.
//! Derived purely from the admitted catalog on load; never serialized or hashed.

use vizier_content_magic::{
    AbilityDefId, AbilityKind, AbilityTrait, CardDefId, CatalogTable, DefinitionCatalog, FaceDefId,
    Layout, StaticCostModifier, StaticRestriction, TriggerEventKind, decode_static_cost_modifier,
};

const HAS_EVENT_BODIES: u8 = 1 << 0;
const HAS_ATTACHMENT_INFORMATION: u8 = 1 << 1;
const HAS_DRAW_CARD_TRIGGERS: u8 = 1 << 2;
const HAS_SELF_COST_REDUCTIONS: u8 = 1 << 3;
const HAS_STANDING_SPELL_RULES: u8 = 1 << 4;
const HAS_EXILE_RECORD_READERS: u8 = 1 << 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FaceSpellInfo {
    pub(crate) card: CardDefId,
    pub(crate) spell_ability: Option<AbilityDefId>,
    pub(crate) is_split: bool,
    pub(crate) has_adventure: bool,
    pub(crate) has_bestow: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PackRuntimeIndex {
    flags: u8,
    face_spell_info: CatalogTable<FaceSpellInfo>,
}

impl PackRuntimeIndex {
    pub(crate) fn build(
        catalog: &DefinitionCatalog,
        static_restrictions: &CatalogTable<Option<StaticRestriction>>,
    ) -> Self {
        let mut flags = 0_u8;
        for ability in &catalog.abilities {
            if flags & HAS_EXILE_RECORD_READERS == 0
                && crate::game::exile_record::ability_reads(catalog, ability)
            {
                flags |= HAS_EXILE_RECORD_READERS;
            }
            if ability.programs.event_body.is_some() {
                flags |= HAS_EVENT_BODIES;
            }
            if flags & HAS_ATTACHMENT_INFORMATION == 0
                && ability
                    .programs
                    .resolution
                    .and_then(|id| catalog.program(id))
                    .and_then(vizier_content_magic::attachment_counter_token::parameters)
                    .is_some()
            {
                flags |= HAS_ATTACHMENT_INFORMATION;
            }
            if flags & HAS_DRAW_CARD_TRIGGERS == 0
                && ability
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.observes(TriggerEventKind::DrawCard))
            {
                flags |= HAS_DRAW_CARD_TRIGGERS;
            }
            if flags & HAS_SELF_COST_REDUCTIONS == 0
                && ability
                    .programs
                    .continuous
                    .iter()
                    .filter_map(|id| catalog.program(*id))
                    .any(is_self_spell_cost_reduction)
            {
                flags |= HAS_SELF_COST_REDUCTIONS;
            }
        }
        if static_restrictions
            .iter()
            .any(|entry| matches!(entry, Some(StaticRestriction::SpellRule { .. })))
        {
            flags |= HAS_STANDING_SPELL_RULES;
        }
        let face_spell_info = catalog.faces.map(|face| {
            let card_def = catalog.card(face.card);
            let is_split = card_def.is_some_and(|card| card.layout == Layout::Split);
            let has_adventure = card_def
                .is_some_and(|card| card.layout == Layout::Adventure && card.faces.len() >= 2);
            let spell_ability = face
                .abilities
                .iter()
                .filter_map(|id| catalog.ability(*id))
                .find(|ability| {
                    ability.kind == AbilityKind::Spell
                        && ability.traits.contains(&AbilityTrait::SpellAbility)
                        && ability.programs.resolution.is_some()
                })
                .map(|ability| ability.id);
            FaceSpellInfo {
                card: face.card,
                spell_ability,
                is_split,
                has_adventure,
                has_bestow: face.bestow_cost.is_some(),
            }
        });
        Self {
            flags,
            face_spell_info,
        }
    }

    #[must_use]
    pub(crate) const fn has_event_bodies(&self) -> bool {
        self.flags & HAS_EVENT_BODIES != 0
    }

    #[must_use]
    pub(crate) const fn reads_exile_record(&self) -> bool {
        self.flags & HAS_EXILE_RECORD_READERS != 0
    }

    #[must_use]
    pub(crate) const fn has_attachment_information(&self) -> bool {
        self.flags & HAS_ATTACHMENT_INFORMATION != 0
    }

    #[must_use]
    pub(crate) const fn has_draw_card_triggers(&self) -> bool {
        self.flags & HAS_DRAW_CARD_TRIGGERS != 0
    }

    #[must_use]
    pub(crate) const fn has_self_cost_reductions(&self) -> bool {
        self.flags & HAS_SELF_COST_REDUCTIONS != 0
    }

    #[must_use]
    pub(crate) const fn has_standing_spell_rules(&self) -> bool {
        self.flags & HAS_STANDING_SPELL_RULES != 0
    }

    #[must_use]
    pub(crate) fn face_spell_info(&self, face: FaceDefId) -> Option<FaceSpellInfo> {
        self.face_spell_info
            .get(usize::try_from(face.index()).ok()?)
            .copied()
    }
}

pub(crate) fn is_self_spell_cost_reduction(program: &vizier_rules::Program) -> bool {
    matches!(
        decode_static_cost_modifier(program),
        Ok(StaticCostModifier::SelfSpellReductionByCount { .. }
            | StaticCostModifier::SelfSpellReductionIfBargained { .. }
            | StaticCostModifier::SelfSpellReductionIfControllerAttacked { .. }
            | StaticCostModifier::SelfSpellReductionIfTargetsTappedCreature { .. }
            | StaticCostModifier::SelfSpellReductionIfControlsSubtype { .. }
            | StaticCostModifier::SelfSpellReductionIfOpponentCounters { .. }
            | StaticCostModifier::SelfSpellReductionIfCondition { .. }
            | StaticCostModifier::SelfSpellReductionIfTargetMatches { .. }
            | StaticCostModifier::SelfSpellIncreaseIfTargetMatches { .. })
    )
}
