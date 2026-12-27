//! Precomputed in-memory catalog indexes used by hot rules queries.
//! Derived purely from the admitted catalog on load; never serialized or hashed.

use vizier_content_magic::{
    AbilityDefId, AbilityDefinition, AbilityKind, AbilityTrait, AbilityZone, ActivationAuthority,
    ActivationSourceDisposition, ActivationTiming, ActivationTracking, AdditionalCostDefinition,
    CardDefId, CatalogTable, DefinitionCatalog, FaceDefId, Layout, StaticCostModifier,
    StaticOperation, StaticRestriction, TriggerEventKind, decode_affinity,
    decode_static_cost_modifier, decode_static_operation,
};
use vizier_rules::{ActionKind, CapturedRuleKind, Operation, Program, ProgramKind, ValueType};

/// Whether the program makes a rule that goads.
fn goads(program: &Program) -> bool {
    let mut blocks = vec![program.operations.as_slice()];
    while let Some(block) = blocks.pop() {
        for operation in block {
            if let Operation::ConstCapturedRule { value, .. } = operation
                && matches!(
                    value,
                    CapturedRuleKind::Goad | CapturedRuleKind::LastingGoad
                )
            {
                return true;
            }
            blocks.extend(vizier_rules::register_flow::blocks(operation));
        }
    }
    false
}

const HAS_EVENT_BODIES: u64 = 1 << 0;
const HAS_ATTACHMENT_INFORMATION: u64 = 1 << 1;
const HAS_DRAW_CARD_TRIGGERS: u64 = 1 << 2;
const HAS_SELF_COST_REDUCTIONS: u64 = 1 << 3;
const HAS_STANDING_SPELL_RULES: u64 = 1 << 4;
const HAS_EXILE_RECORD_READERS: u64 = 1 << 5;
const HAS_MADNESS: u64 = 1 << 6;
const HAS_DISCARD_TO_BATTLEFIELD: u64 = 1 << 7;
const HAS_SUSPEND: u64 = 1 << 8;
const HAS_DAMAGE_TRIGGERS: u64 = 1 << 9;
const HAS_STEP_TRIGGERS: u64 = 1 << 10;
const HAS_DAY_NIGHT_INIT: u64 = 1 << 11;
const HAS_PREPARED: u64 = 1 << 12;
const HAS_ROOMS: u64 = 1 << 13;
const HAS_START_YOUR_ENGINES: u64 = 1 << 14;
const HAS_WARD_OR_TARGET_TRIGGERS: u64 = 1 << 15;
const HAS_CLASS_OR_MONSTROSITY_TRIGGERS: u64 = 1 << 16;
const HAS_LEGENDARY: u64 = 1 << 17;
const HAS_GOADERS: u64 = 1 << 18;
const HAS_MIRACLE: u64 = 1 << 19;
const HAS_NON_BATTLEFIELD_ETB_TRIGGERS: u64 = 1 << 20;
const HAS_NON_BATTLEFIELD_STEP_TRIGGERS: u64 = 1 << 21;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SimpleTapMana {
    pub(crate) ordinal: u32,
    pub(crate) kind: crate::state::ManaKind,
    pub(crate) amount: i64,
    pub(crate) is_snow: bool,
    pub(crate) is_creature: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "precomputed per-face fast-path flags loaded once from the catalog"
)]
pub(crate) struct FaceSpellInfo {
    pub(crate) card: CardDefId,
    pub(crate) spell_ability: Option<AbilityDefId>,
    pub(crate) is_split: bool,
    pub(crate) has_adventure: bool,
    pub(crate) has_bestow: bool,
    pub(crate) has_self_cost_modifier: bool,
    pub(crate) has_affinity_or_undaunted: bool,
    pub(crate) has_counted_additional_cost: bool,
    pub(crate) has_simple_mana_cost: bool,
    pub(crate) is_plain_hand_spell: bool,
    pub(crate) is_plain_land: bool,
    pub(crate) has_distinct_printed_ordinals: bool,
    pub(crate) has_mana_ability: bool,
    pub(crate) simple_tap_mana: Option<SimpleTapMana>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PackRuntimeIndex {
    flags: u64,
    /// The abilities that state a static goad, in order of their ids.
    static_goads: Vec<AbilityDefId>,
    face_spell_info: CatalogTable<FaceSpellInfo>,
}

impl PackRuntimeIndex {
    pub(crate) fn build(
        catalog: &DefinitionCatalog,
        static_restrictions: &CatalogTable<Option<StaticRestriction>>,
    ) -> Self {
        let mut flags = 0_u64;
        if catalog
            .registries
            .keywords
            .id_for("Start your engines!")
            .is_some()
        {
            flags |= HAS_START_YOUR_ENGINES;
        }
        if catalog.registries.supertypes.id_for("Legendary").is_some() {
            flags |= HAS_LEGENDARY;
        }
        for ability in &catalog.abilities {
            if flags & HAS_EXILE_RECORD_READERS == 0
                && crate::game::exile_record::ability_reads(catalog, ability)
            {
                flags |= HAS_EXILE_RECORD_READERS;
            }
            if ability.programs.event_body.is_some() {
                flags |= HAS_EVENT_BODIES;
            }
            if flags & HAS_ROOMS == 0
                && vizier_content_magic::room_unlock_selection(catalog, ability.id).is_some()
            {
                flags |= HAS_ROOMS;
            }
            if (flags & (HAS_DAY_NIGHT_INIT | HAS_PREPARED)) != (HAS_DAY_NIGHT_INIT | HAS_PREPARED)
                && let Some(program) = ability
                    .programs
                    .replacement
                    .and_then(|id| catalog.program(id))
            {
                match decode_static_operation(program) {
                    Ok(StaticOperation::InitializeDayAsEnters) => flags |= HAS_DAY_NIGHT_INIT,
                    Ok(StaticOperation::EntersPrepared) => flags |= HAS_PREPARED,
                    _ => {}
                }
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
            if let Some(trigger) = ability.trigger.as_ref() {
                if flags & HAS_DRAW_CARD_TRIGGERS == 0
                    && trigger.observes(TriggerEventKind::DrawCard)
                {
                    flags |= HAS_DRAW_CARD_TRIGGERS;
                }
                if flags & HAS_WARD_OR_TARGET_TRIGGERS == 0
                    && trigger.observes(TriggerEventKind::BecomesTarget)
                {
                    flags |= HAS_WARD_OR_TARGET_TRIGGERS;
                }
                if flags & HAS_CLASS_OR_MONSTROSITY_TRIGGERS == 0
                    && std::iter::once(&trigger.event)
                        .chain(&trigger.additional_events)
                        .any(|event| {
                            matches!(
                                event,
                                TriggerEventKind::BecomesMonstrous
                                    | TriggerEventKind::ClassLevel(_)
                            )
                        })
                {
                    flags |= HAS_CLASS_OR_MONSTROSITY_TRIGGERS;
                }
                if ability.kind == AbilityKind::Triggered
                    && ability.traits.contains(&AbilityTrait::TriggeredAbility)
                    && ability.programs.resolution.is_some()
                {
                    let non_battlefield = ability
                        .active_zones
                        .zones
                        .iter()
                        .any(|zone| *zone != AbilityZone::Battlefield);
                    if flags & HAS_DAMAGE_TRIGGERS == 0
                        && trigger.observes(TriggerEventKind::Damage)
                    {
                        flags |= HAS_DAMAGE_TRIGGERS;
                    }
                    if flags & HAS_STEP_TRIGGERS == 0
                        && trigger.observes(TriggerEventKind::StepOrPhase)
                    {
                        flags |= HAS_STEP_TRIGGERS;
                    }
                    if non_battlefield
                        && flags & HAS_NON_BATTLEFIELD_STEP_TRIGGERS == 0
                        && trigger.observes(TriggerEventKind::StepOrPhase)
                    {
                        flags |= HAS_NON_BATTLEFIELD_STEP_TRIGGERS;
                    }
                    if non_battlefield
                        && flags & HAS_NON_BATTLEFIELD_ETB_TRIGGERS == 0
                        && trigger.observes(TriggerEventKind::ZoneChange)
                    {
                        flags |= HAS_NON_BATTLEFIELD_ETB_TRIGGERS;
                    }
                }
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
        for entry in static_restrictions {
            match entry {
                Some(StaticRestriction::SpellRule { .. }) => flags |= HAS_STANDING_SPELL_RULES,
                Some(StaticRestriction::OpponentDiscardToBattlefield { .. }) => {
                    flags |= HAS_DISCARD_TO_BATTLEFIELD;
                }
                _ => {}
            }
        }
        let mut static_goads = catalog
            .abilities
            .iter()
            .filter(|ability| {
                ability.static_contributions.iter().any(|part| {
                    catalog
                        .static_operations(part.program)
                        .is_ok_and(|found| found.contains(&StaticOperation::Goaded))
                })
            })
            .map(|ability| ability.id)
            .collect::<Vec<_>>();
        static_goads.sort_unstable();
        if !static_goads.is_empty() || catalog.programs.iter().any(goads) {
            flags |= HAS_GOADERS;
        }
        let undaunted = catalog.registries.keywords.id_for("Undaunted");
        let snow_supertype = catalog.registries.supertypes.id_for("Snow");
        let legendary_supertype = catalog.registries.supertypes.id_for("Legendary");
        let creature_type = catalog.registries.card_types.id_for("Creature");
        let land_type = catalog.registries.card_types.id_for("Land");
        let safe_evergreen_keywords = [
            "Flying",
            "First strike",
            "Double strike",
            "Deathtouch",
            "Haste",
            "Hexproof",
            "Indestructible",
            "Lifelink",
            "Menace",
            "Reach",
            "Trample",
            "Vigilance",
            "Defender",
            "Flash",
            "Shroud",
        ]
        .into_iter()
        .filter_map(|name| catalog.registries.keywords.id_for(name))
        .collect::<Vec<_>>();
        let face_spell_info = catalog.faces.map(|face| {
            if face.madness_cost.is_some() {
                flags |= HAS_MADNESS;
            }
            if face.suspend.is_some() {
                flags |= HAS_SUSPEND;
            }
            if face.miracle_cost.is_some() {
                flags |= HAS_MIRACLE;
            }
            let card_def = catalog.card(face.card);
            let is_split = card_def.is_some_and(|card| card.layout == Layout::Split);
            let has_adventure = card_def
                .is_some_and(|card| card.layout == Layout::Adventure && card.faces.len() >= 2);
            let mut spell_ability = None;
            let mut has_self_cost_modifier = false;
            let mut has_affinity_or_undaunted =
                undaunted.is_some_and(|keyword| face.keywords.contains(&keyword));
            let mut has_counted_additional_cost = false;
            let mut has_mana_ability = false;
            let mut mana_ability_count = 0_usize;
            let mut sole_mana_ability = None;
            let has_distinct_printed_ordinals = distinct_printed_ordinals(catalog, &face.abilities);
            let mut has_simple_mana_cost = card_def
                .is_some_and(|card| card.layout == Layout::Normal)
                && !is_split
                && !has_adventure
                && face.kicker_cost.is_none()
                && face.kicker_additional_costs.is_empty()
                && face.bestow_cost.is_none()
                && face.buyback.is_none()
                && face.evoke_cost.is_none()
                && face.evoke_additional_costs.is_empty()
                && face.sneak_cost.is_none()
                && face.flashback_cost.is_none()
                && face.flashback_additional_costs.is_empty()
                && face.harmonize_cost.is_none()
                && face.mayhem.is_none()
                && face.freerunning_cost.is_none()
                && face.prowl_cost.is_none()
                && face.spectacle_cost.is_none()
                && face.disturb_cost.is_none()
                && face.converted_cast_cost.is_none()
                && face.escape.is_none()
                && face.suspend.is_none()
                && face.madness_cost.is_none()
                && face.miracle_cost.is_none()
                && !face.graveyard_discard_permission
                && face.mutate.is_none()
                && face.splice.is_empty();
            for &id in &face.abilities {
                let Some(ability) = catalog.ability(id) else {
                    has_simple_mana_cost = false;
                    continue;
                };
                if is_mana_ability(ability) {
                    has_mana_ability = true;
                    mana_ability_count += 1;
                    sole_mana_ability = Some(ability);
                }
                if has_simple_mana_cost
                    && (ability.kind != AbilityKind::Spell
                        || ability.activation.is_some()
                        || ability.trigger.is_some()
                        || !ability.additional_costs.is_empty()
                        || ability.target_count_cost_increase.is_some()
                        || ability.mode_choice.is_some()
                        || !ability.programs.continuous.is_empty()
                        || ability.programs.replacement.is_some()
                        || ability.programs.cost.is_some()
                        || !ability
                            .traits
                            .iter()
                            .all(|t| matches!(t, AbilityTrait::SpellAbility)))
                {
                    has_simple_mana_cost = false;
                }
                if spell_ability.is_none()
                    && ability.kind == AbilityKind::Spell
                    && ability.traits.contains(&AbilityTrait::SpellAbility)
                    && ability.programs.resolution.is_some()
                {
                    spell_ability = Some(ability.id);
                }
                if !has_counted_additional_cost
                    && ability
                        .additional_costs
                        .iter()
                        .any(|cost| matches!(cost, AdditionalCostDefinition::Counted { .. }))
                {
                    has_counted_additional_cost = true;
                }
                if !has_self_cost_modifier || !has_affinity_or_undaunted {
                    for &program_id in &ability.programs.continuous {
                        let Some(program) = catalog.program(program_id) else {
                            continue;
                        };
                        if !has_self_cost_modifier && is_self_spell_cost_reduction(program) {
                            has_self_cost_modifier = true;
                        }
                        if !has_affinity_or_undaunted && decode_affinity(program).is_some() {
                            has_affinity_or_undaunted = true;
                        }
                    }
                }
            }
            let is_plain_hand_spell = has_simple_mana_cost
                && face.gift.is_none()
                && !has_self_cost_modifier
                && !has_affinity_or_undaunted
                && !has_counted_additional_cost
                && face
                    .keywords
                    .iter()
                    .all(|keyword| safe_evergreen_keywords.contains(keyword));
            let is_plain_land = card_def.is_some_and(|card| card.layout == Layout::Normal)
                && land_type.is_some_and(|land| face.type_line.card_types.as_slice() == [land])
                && !legendary_supertype
                    .is_some_and(|legendary| face.type_line.supertypes.contains(&legendary))
                && face.keywords.is_empty()
                && face.abilities.iter().all(|id| {
                    catalog.ability(*id).is_some_and(|ability| {
                        ability.kind == AbilityKind::Activated
                            && ability.programs.continuous.is_empty()
                            && ability.programs.replacement.is_none()
                            && ability.trigger.is_none()
                    })
                });
            let is_snow =
                snow_supertype.is_some_and(|snow| face.type_line.supertypes.contains(&snow));
            let is_creature =
                creature_type.is_some_and(|creature| face.type_line.card_types.contains(&creature));
            let simple_tap_mana = (card_def.is_some_and(|card| card.layout == Layout::Normal)
                && has_distinct_printed_ordinals
                && mana_ability_count == 1)
                .then(|| {
                    sole_mana_ability.and_then(|ability| {
                        decode_simple_tap_mana(catalog, ability, is_snow, is_creature)
                    })
                })
                .flatten();
            FaceSpellInfo {
                card: face.card,
                spell_ability,
                is_split,
                has_adventure,
                has_bestow: face.bestow_cost.is_some(),
                has_self_cost_modifier,
                has_affinity_or_undaunted,
                has_counted_additional_cost,
                has_simple_mana_cost,
                is_plain_hand_spell,
                is_plain_land,
                has_distinct_printed_ordinals,
                has_mana_ability,
                simple_tap_mana,
            }
        });
        Self {
            flags,
            static_goads,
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
    pub(crate) fn states_goad(&self, ability: AbilityDefId) -> bool {
        self.static_goads.binary_search(&ability).is_ok()
    }

    /// A card of the pack can goad a creature.
    #[must_use]
    pub(crate) const fn has_goaders(&self) -> bool {
        self.flags & HAS_GOADERS != 0
    }

    #[must_use]
    pub(crate) const fn has_madness(&self) -> bool {
        self.flags & HAS_MADNESS != 0
    }

    #[must_use]
    pub(crate) const fn has_discard_to_battlefield(&self) -> bool {
        self.flags & HAS_DISCARD_TO_BATTLEFIELD != 0
    }

    #[must_use]
    pub(crate) const fn has_suspend(&self) -> bool {
        self.flags & HAS_SUSPEND != 0
    }

    #[must_use]
    pub(crate) const fn has_damage_triggers(&self) -> bool {
        self.flags & HAS_DAMAGE_TRIGGERS != 0
    }

    #[must_use]
    pub(crate) const fn has_step_triggers(&self) -> bool {
        self.flags & HAS_STEP_TRIGGERS != 0
    }

    #[must_use]
    pub(crate) const fn has_day_night_init(&self) -> bool {
        self.flags & HAS_DAY_NIGHT_INIT != 0
    }

    #[must_use]
    pub(crate) const fn has_prepared(&self) -> bool {
        self.flags & HAS_PREPARED != 0
    }

    #[must_use]
    pub(crate) const fn has_rooms(&self) -> bool {
        self.flags & HAS_ROOMS != 0
    }

    #[must_use]
    pub(crate) const fn has_start_your_engines(&self) -> bool {
        self.flags & HAS_START_YOUR_ENGINES != 0
    }

    #[must_use]
    pub(crate) const fn has_ward_or_target_triggers(&self) -> bool {
        self.flags & HAS_WARD_OR_TARGET_TRIGGERS != 0
    }

    #[must_use]
    pub(crate) const fn has_class_or_monstrosity_triggers(&self) -> bool {
        self.flags & HAS_CLASS_OR_MONSTROSITY_TRIGGERS != 0
    }

    #[must_use]
    pub(crate) const fn has_legendary(&self) -> bool {
        self.flags & HAS_LEGENDARY != 0
    }

    #[must_use]
    pub(crate) const fn has_miracle(&self) -> bool {
        self.flags & HAS_MIRACLE != 0
    }

    #[must_use]
    pub(crate) const fn has_non_battlefield_etb_triggers(&self) -> bool {
        self.flags & HAS_NON_BATTLEFIELD_ETB_TRIGGERS != 0
    }

    #[must_use]
    pub(crate) const fn has_non_battlefield_step_triggers(&self) -> bool {
        self.flags & HAS_NON_BATTLEFIELD_STEP_TRIGGERS != 0
    }

    #[inline]
    #[must_use]
    pub(crate) fn face_spell_info(&self, face: FaceDefId) -> Option<FaceSpellInfo> {
        self.face_spell_info
            .get(usize::try_from(face.index()).ok()?)
            .copied()
    }
}

fn distinct_printed_ordinals(catalog: &DefinitionCatalog, abilities: &[AbilityDefId]) -> bool {
    if abilities.len() > 8 {
        return false;
    }
    let mut ordinals = [0_u32; 8];
    for (index, id) in abilities.iter().enumerate() {
        let Some(ability) = catalog.ability(*id) else {
            return false;
        };
        if ordinals[..index].contains(&ability.ordinal) {
            return false;
        }
        ordinals[index] = ability.ordinal;
    }
    true
}

fn is_mana_ability(ability: &AbilityDefinition) -> bool {
    ability.kind == AbilityKind::Activated
        && ability.traits.contains(&AbilityTrait::ManaAbility)
        && ability
            .activation
            .as_ref()
            .is_some_and(|activation| activation.is_mana_ability)
}

fn decode_simple_tap_mana(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    is_snow: bool,
    is_creature: bool,
) -> Option<SimpleTapMana> {
    if !ability
        .active_zones
        .zones
        .contains(&AbilityZone::Battlefield)
        || crate::mana_ability_needs_activation(ability)
        || !ability.additional_costs.is_empty()
        || ability.programs.condition.is_some()
        || ability.activation_time_source_counter_payment().is_some()
        || ability.mode_choice.is_some()
    {
        return None;
    }
    let activation = ability.activation.as_ref()?;
    if !activation.is_mana_ability
        || !activation.taps_source
        || activation.untaps_source
        || activation.loyalty_cost.is_some()
        || activation.mana_cost.is_some()
        || activation.dynamic_mana_cost.is_some()
        || activation.variable_mana_cost_counter.is_some()
        || activation.source_disposition != ActivationSourceDisposition::None
        || activation.source_counter_cost.is_some()
        || activation.notes_mana_kind_slot.is_some()
        || !activation.mana_spend_restrictions.is_empty()
        || !activation.conditions.is_empty()
        || activation.timing != ActivationTiming::Any
        || activation.tracking != ActivationTracking::None
        || activation.authority != ActivationAuthority::Controller
        || activation.cost_adjustment.is_some()
        || !activation.mana_kind_choices.is_empty()
        || activation.mana_colors_among.is_some()
    {
        return None;
    }
    let program = catalog.program(ability.programs.resolution?)?;
    if !program.captures.is_empty()
        || !matches!(
            program.kind,
            ProgramKind::ActivatedCost | ProgramKind::Resolution
        )
    {
        return None;
    }
    let [player] = program.parameters.as_slice() else {
        return None;
    };
    if player.value_type != ValueType::Player {
        return None;
    }
    let [
        Operation::ConstInt {
            out: kind_reg,
            value: kind_val,
        },
        Operation::ConstInt {
            out: amount_reg,
            value: amount_val,
        },
        Operation::ApplyAction {
            kind: ActionKind::AddResource,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if inputs.as_slice() != [*player, *kind_reg, *amount_reg]
        || *amount_val <= 0
        || u32::try_from(*amount_val).is_err()
    {
        return None;
    }
    let kind = match *kind_val {
        0 => crate::state::ManaKind::White,
        1 => crate::state::ManaKind::Blue,
        2 => crate::state::ManaKind::Black,
        3 => crate::state::ManaKind::Red,
        4 => crate::state::ManaKind::Green,
        5 => crate::state::ManaKind::Colorless,
        _ => return None,
    };
    Some(SimpleTapMana {
        ordinal: ability.ordinal,
        kind,
        amount: *amount_val,
        is_snow,
        is_creature,
    })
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
