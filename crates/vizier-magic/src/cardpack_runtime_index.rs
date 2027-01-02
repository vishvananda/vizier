//! Precomputed in-memory catalog indexes used by hot rules queries.
//! Derived purely from the admitted catalog on load; never serialized or hashed.

use vizier_content_magic::{
    AbilityDefId, AbilityDefinition, AbilityKind, AbilityTrait, AbilityZone, ActivationAuthority,
    ActivationManaCost, ActivationSourceDisposition, ActivationTiming, ActivationTracking,
    AdditionalCostDefinition, CardDefId, CastingBranch, CatalogTable, DefinitionCatalog, FaceDefId,
    FaceDefinition, Layout, ProgramId, StaticCostModifier, StaticOperation, StaticRestriction,
    TriggerCapture, TriggerEventKind, decode_affinity, decode_static_cost_modifier,
    decode_static_operation, decode_static_operations,
};
use vizier_rules::{
    ActionKind, Capability, CapturedRuleKind, Operation, Program, ProgramKind, ProhibitedAct,
    ResolvingSpellExit, SpellAbility, SpellChange, ValueType,
};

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

/// The payment switches of the spell abilities that a change gives (rules
/// 702.51, 702.66 and 702.126). A card that gives such an ability does not
/// register its keyword.
fn granted_spell_flags(changes: &[SpellChange]) -> u64 {
    let mut flags = 0;
    if changes.contains(&SpellChange::GrantAbility(SpellAbility::Convoke)) {
        flags |= HAS_CONVOKE;
    }
    if changes.contains(&SpellChange::GrantAbility(SpellAbility::Delve)) {
        flags |= HAS_DELVE;
    }
    if changes.contains(&SpellChange::GrantAbility(SpellAbility::Improvise)) {
        flags |= HAS_IMPROVISE;
    }
    flags
}

/// The switches of the changes that a resolving program gives to spells.
fn program_grant_flags(program: &Program) -> u64 {
    let mut flags = 0;
    let mut blocks = vec![program.operations.as_slice()];
    while let Some(block) = blocks.pop() {
        for operation in block {
            if let Operation::ChangeSpell { changes, .. } = operation {
                flags |= granted_spell_flags(changes);
            }
            blocks.extend(vizier_rules::register_flow::blocks(operation));
        }
    }
    flags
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
const HAS_LIFE_CHANGE_TRIGGERS: u64 = 1 << 22;
const HAS_PERMANENT_TAP_TRIGGERS: u64 = 1 << 23;
const HAS_MANA_ACTIVATION_TRIGGERS: u64 = 1 << 24;
const HAS_TOXIC: u64 = 1 << 25;
const HAS_LIFELINK: u64 = 1 << 26;
const HAS_DEATHTOUCH: u64 = 1 << 27;
const HAS_INFECT_OR_WITHER: u64 = 1 << 28;
const HAS_ENLIST: u64 = 1 << 29;
const HAS_EXERT: u64 = 1 << 30;
const HAS_BLOCK_TRIGGERS: u64 = 1 << 31;
const HAS_BLOCK_PAIR_OBSERVERS: u64 = 1 << 61;
const HAS_UNBLOCKED_TRIGGERS: u64 = 1 << 32;
const HAS_ASSASSIN_SUBTYPE: u64 = 1 << 33;
const HAS_PLANES_OR_SCHEMES: u64 = 1 << 34;
const HAS_LINGERING_STATIC: u64 = 1 << 35;
const HAS_SPELL_EXIT_SHUFFLE: u64 = 1 << 36;
const HAS_DISCARD_REPLACEMENT: u64 = 1 << 37;
const HAS_LIFE_REPLACEMENT: u64 = 1 << 38;
const HAS_DRAW_REPLACEMENT: u64 = 1 << 39;
const HAS_DESTRUCTION_PROTECTION: u64 = 1 << 40;
const HAS_ATTACK_REQUIREMENTS: u64 = 1 << 41;
const HAS_FORCED_BLOCKING: u64 = 1 << 42;
const HAS_BLOCKER_COUNT_RULES: u64 = 1 << 43;
const HAS_WATERBEND: u64 = 1 << 44;
const HAS_ASSIST: u64 = 1 << 45;
const HAS_MUTATE: u64 = 1 << 46;
const HAS_SPLICE: u64 = 1 << 47;
const HAS_CONSPIRE: u64 = 1 << 48;
const HAS_UNCAST_ENTRY_EXILE: u64 = 1 << 49;
const HAS_TOP_EXILE_GRANT: u64 = 1 << 50;
const HAS_MANA_DAMAGE: u64 = 1 << 51;
const HAS_RING: u64 = 1 << 52;
const HAS_PAID_FLASH: u64 = 1 << 53;
const HAS_CONVOKE: u64 = 1 << 54;
const HAS_DELVE: u64 = 1 << 55;
const HAS_IMPROVISE: u64 = 1 << 56;
const HAS_PHASING: u64 = 1 << 57;
const HAS_EPIC: u64 = 1 << 58;
const HAS_FIRST_TOKEN_RULES: u64 = 1 << 62;
const HAS_INFECT_RECIPIENTS: u64 = 1 << 60;
const HAS_FINAL_CHAPTER_OBSERVERS: u64 = 1 << 59;
const HAS_VOTE_OBSERVERS: u64 = 1 << 63;

const CARD_MAY_HAVE_MANA_ABILITY: u16 = 1 << 0;
const CARD_MAY_HAVE_NON_MANA_ACTIVATED: u16 = 1 << 1;
const CARD_MANA_ONLY_TAP: u16 = 1 << 2;
const CARD_NON_BATTLEFIELD_STEP_TRIGGER: u16 = 1 << 3;
const CARD_NON_BATTLEFIELD_ETB_TRIGGER: u16 = 1 << 4;
const CARD_DRAW_CARD_TRIGGER: u16 = 1 << 5;
const CARD_HAS_MIRACLE: u16 = 1 << 6;
const CARD_NON_BATTLEFIELD_TRIGGER: u16 = 1 << 7;
const CARD_READS_SIZE: u16 = 1 << 8;
const CARD_TRIGGERS_ON_HARM: u16 = 1 << 9;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SimpleTapMana {
    pub(crate) ordinal: u32,
    pub(crate) kind: crate::state::ManaKind,
    pub(crate) amount: i64,
    pub(crate) is_snow: bool,
    pub(crate) is_creature: bool,
    pub(crate) is_basic_land: bool,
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
    pub(crate) has_fixed_mana_cost: bool,
    pub(crate) has_spell_targets: bool,
    pub(crate) is_plain_hand_spell: bool,
    pub(crate) is_plain_land: bool,
    pub(crate) can_cast_at_instant_speed: bool,
    pub(crate) has_distinct_printed_ordinals: bool,
    pub(crate) has_printed_characteristics: bool,
    pub(crate) has_play_permission: bool,
    pub(crate) has_mana_ability: bool,
    pub(crate) plain_mana_value: Option<i64>,
    pub(crate) simple_tap_mana: Option<SimpleTapMana>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PackRuntimeIndex {
    flags: u64,
    pub(crate) grants_prowl: bool,
    pub(crate) grants_freerunning: bool,
    pub(crate) has_activation_spending_grants: bool,
    /// The abilities that state a static goad, in order of their ids.
    static_goads: Vec<AbilityDefId>,
    /// The abilities whose resolution gives a player an offered cost, by the
    /// program of that rule, in order of the programs.
    offering: Vec<(ProgramId, AbilityDefId)>,
    face_spell_info: CatalogTable<FaceSpellInfo>,
    card_ability_flags: CatalogTable<u16>,
}

impl PackRuntimeIndex {
    /// The first ability that states the offered cost of `program`.
    pub(crate) fn offering(&self, program: ProgramId) -> Option<AbilityDefId> {
        let place = self
            .offering
            .binary_search_by_key(&program, |(named, _)| *named)
            .ok()?;
        Some(self.offering[place].1)
    }

    pub(crate) fn build(
        catalog: &DefinitionCatalog,
        static_restrictions: &CatalogTable<Option<StaticRestriction>>,
    ) -> Self {
        let mut flags = scan_catalog_registries(catalog);
        flags |= scan_abilities(catalog);
        let (static_flags, grants_prowl, grants_freerunning) =
            scan_static_restrictions(static_restrictions);
        flags |= static_flags;
        let mut has_activation_spending_grants = false;
        flags |= scan_programs(catalog, &mut has_activation_spending_grants);
        let static_goads = collect_static_goads(catalog);
        let offering = collect_offering(catalog);
        if !static_goads.is_empty() || catalog.programs.iter().any(goads) {
            flags |= HAS_GOADERS | HAS_ATTACK_REQUIREMENTS;
        }
        let face_spell_info = build_face_spell_info(catalog, static_restrictions, &mut flags);
        let land_type = catalog.registries.card_types.id_for("Land");
        let card_ability_flags = catalog.cards.map(|card| {
            let mut card_flags = 0_u16;
            if card.layout == Layout::Split {
                card_flags |= CARD_MAY_HAVE_NON_MANA_ACTIVATED;
            }
            let mut any_land = false;
            let mut any_ability = false;
            for face_id in &card.faces {
                let Some(face) = catalog.face(*face_id) else {
                    continue;
                };
                if land_type.is_some_and(|land| face.type_line.card_types.contains(&land)) {
                    any_land = true;
                    card_flags |= CARD_MAY_HAVE_MANA_ABILITY;
                }
                if !face.abilities.is_empty() {
                    any_ability = true;
                }
                if face.miracle_cost.is_some() {
                    card_flags |= CARD_HAS_MIRACLE;
                }
                for ability_id in &face.abilities {
                    let Some(ability) = catalog.ability(*ability_id) else {
                        continue;
                    };
                    if card_flags & CARD_READS_SIZE == 0 && ability_reads_size(catalog, ability) {
                        card_flags |= CARD_READS_SIZE;
                    }
                    if card_flags & CARD_TRIGGERS_ON_HARM == 0 && ability_triggers_on_harm(ability)
                    {
                        card_flags |= CARD_TRIGGERS_ON_HARM;
                    }
                    if let Some(trigger) = ability.trigger.as_ref() {
                        if trigger.observes(TriggerEventKind::DrawCard) {
                            card_flags |= CARD_DRAW_CARD_TRIGGER;
                        }
                        if ability.kind == AbilityKind::Triggered
                            && ability.traits.contains(&AbilityTrait::TriggeredAbility)
                            && ability.programs.resolution.is_some()
                            && ability
                                .active_zones
                                .zones
                                .iter()
                                .any(|zone| *zone != AbilityZone::Battlefield)
                        {
                            card_flags |= CARD_NON_BATTLEFIELD_TRIGGER;
                            if trigger.observes(TriggerEventKind::StepOrPhase) {
                                card_flags |= CARD_NON_BATTLEFIELD_STEP_TRIGGER;
                            }
                            if trigger.observes(TriggerEventKind::ZoneChange) {
                                card_flags |= CARD_NON_BATTLEFIELD_ETB_TRIGGER;
                            }
                        }
                    }
                    if ability.kind != AbilityKind::Activated {
                        continue;
                    }
                    let is_mana = ability.traits.contains(&AbilityTrait::ManaAbility)
                        && ability
                            .activation
                            .as_ref()
                            .is_some_and(|activation| activation.is_mana_ability);
                    if is_mana {
                        card_flags |= CARD_MAY_HAVE_MANA_ABILITY;
                    }
                    if !is_mana || crate::mana_ability_needs_activation(catalog, ability) {
                        card_flags |= CARD_MAY_HAVE_NON_MANA_ACTIVATED;
                    }
                }
            }
            if card.faces.len() == 1 && any_land && !any_ability {
                card_flags |= CARD_MANA_ONLY_TAP;
            }
            card_flags
        });
        Self {
            flags,
            grants_prowl,
            grants_freerunning,
            has_activation_spending_grants,
            static_goads,
            offering,
            face_spell_info,
            card_ability_flags,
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
    pub(crate) const fn has_infect_recipients(&self) -> bool {
        self.flags & HAS_INFECT_RECIPIENTS != 0
    }

    #[must_use]
    pub(crate) const fn has_attachment_information(&self) -> bool {
        self.flags & HAS_ATTACHMENT_INFORMATION != 0
    }

    #[must_use]
    pub(crate) const fn has_first_token_rules(&self) -> bool {
        self.flags & HAS_FIRST_TOKEN_RULES != 0
    }

    #[must_use]
    pub(crate) const fn has_vote_observers(&self) -> bool {
        self.flags & HAS_VOTE_OBSERVERS != 0
    }

    #[must_use]
    pub(crate) const fn has_final_chapter_observers(&self) -> bool {
        self.flags & HAS_FINAL_CHAPTER_OBSERVERS != 0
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

    #[must_use]
    pub(crate) const fn has_life_change_triggers(&self) -> bool {
        self.flags & HAS_LIFE_CHANGE_TRIGGERS != 0
    }

    #[must_use]
    pub(crate) const fn has_permanent_tap_triggers(&self) -> bool {
        self.flags & HAS_PERMANENT_TAP_TRIGGERS != 0
    }

    #[must_use]
    pub(crate) const fn has_mana_activation_triggers(&self) -> bool {
        self.flags & HAS_MANA_ACTIVATION_TRIGGERS != 0
    }

    #[must_use]
    pub(crate) const fn has_toxic(&self) -> bool {
        self.flags & HAS_TOXIC != 0
    }

    #[must_use]
    pub(crate) const fn has_lifelink(&self) -> bool {
        self.flags & HAS_LIFELINK != 0
    }

    #[must_use]
    pub(crate) const fn has_deathtouch(&self) -> bool {
        self.flags & HAS_DEATHTOUCH != 0
    }

    #[must_use]
    pub(crate) const fn has_infect_or_wither(&self) -> bool {
        self.flags & HAS_INFECT_OR_WITHER != 0
    }

    #[must_use]
    pub(crate) const fn has_enlist(&self) -> bool {
        self.flags & HAS_ENLIST != 0
    }

    #[must_use]
    pub(crate) const fn has_exert(&self) -> bool {
        self.flags & HAS_EXERT != 0
    }

    #[must_use]
    pub(crate) const fn has_block_triggers(&self) -> bool {
        self.flags & HAS_BLOCK_TRIGGERS != 0
    }

    #[must_use]
    pub(crate) const fn has_block_pair_observers(&self) -> bool {
        self.flags & HAS_BLOCK_PAIR_OBSERVERS != 0
    }

    #[must_use]
    pub(crate) const fn has_unblocked_triggers(&self) -> bool {
        self.flags & HAS_UNBLOCKED_TRIGGERS != 0
    }

    #[must_use]
    pub(crate) const fn has_assassin_subtype(&self) -> bool {
        self.flags & HAS_ASSASSIN_SUBTYPE != 0
    }

    #[must_use]
    pub(crate) const fn has_planes_or_schemes(&self) -> bool {
        self.flags & HAS_PLANES_OR_SCHEMES != 0
    }

    #[must_use]
    pub(crate) const fn has_lingering_static(&self) -> bool {
        self.flags & HAS_LINGERING_STATIC != 0
    }

    #[must_use]
    pub(crate) const fn has_spell_exit_shuffle(&self) -> bool {
        self.flags & HAS_SPELL_EXIT_SHUFFLE != 0
    }

    #[must_use]
    pub(crate) const fn has_discard_replacement(&self) -> bool {
        self.flags & HAS_DISCARD_REPLACEMENT != 0
    }

    #[must_use]
    pub(crate) const fn has_life_replacement(&self) -> bool {
        self.flags & HAS_LIFE_REPLACEMENT != 0
    }

    #[must_use]
    pub(crate) const fn has_draw_replacement(&self) -> bool {
        self.flags & HAS_DRAW_REPLACEMENT != 0
    }

    #[must_use]
    pub(crate) const fn has_destruction_protection(&self) -> bool {
        self.flags & HAS_DESTRUCTION_PROTECTION != 0
    }

    #[must_use]
    pub(crate) const fn has_attack_requirements(&self) -> bool {
        self.flags & HAS_ATTACK_REQUIREMENTS != 0
    }

    #[must_use]
    pub(crate) const fn has_forced_blocking(&self) -> bool {
        self.flags & HAS_FORCED_BLOCKING != 0
    }

    #[must_use]
    pub(crate) const fn has_blocker_count_rules(&self) -> bool {
        self.flags & HAS_BLOCKER_COUNT_RULES != 0
    }

    #[must_use]
    pub(crate) const fn has_waterbend(&self) -> bool {
        self.flags & HAS_WATERBEND != 0
    }

    #[must_use]
    pub(crate) const fn has_assist(&self) -> bool {
        self.flags & HAS_ASSIST != 0
    }

    #[must_use]
    pub(crate) const fn has_mutate(&self) -> bool {
        self.flags & HAS_MUTATE != 0
    }

    #[must_use]
    pub(crate) const fn has_splice(&self) -> bool {
        self.flags & HAS_SPLICE != 0
    }

    #[must_use]
    pub(crate) const fn has_conspire(&self) -> bool {
        self.flags & HAS_CONSPIRE != 0
    }

    #[must_use]
    pub(crate) const fn has_uncast_entry_exile(&self) -> bool {
        self.flags & HAS_UNCAST_ENTRY_EXILE != 0
    }

    #[must_use]
    pub(crate) const fn has_top_exile_grant(&self) -> bool {
        self.flags & HAS_TOP_EXILE_GRANT != 0
    }

    #[must_use]
    pub(crate) const fn has_mana_damage(&self) -> bool {
        self.flags & HAS_MANA_DAMAGE != 0
    }

    #[must_use]
    pub(crate) const fn has_ring(&self) -> bool {
        self.flags & HAS_RING != 0
    }

    #[must_use]
    pub(crate) const fn has_paid_flash(&self) -> bool {
        self.flags & HAS_PAID_FLASH != 0
    }

    #[must_use]
    pub(crate) const fn has_convoke(&self) -> bool {
        self.flags & HAS_CONVOKE != 0
    }

    #[must_use]
    pub(crate) const fn has_delve(&self) -> bool {
        self.flags & HAS_DELVE != 0
    }

    #[must_use]
    pub(crate) const fn has_improvise(&self) -> bool {
        self.flags & HAS_IMPROVISE != 0
    }

    #[must_use]
    pub(crate) const fn has_phasing(&self) -> bool {
        self.flags & HAS_PHASING != 0
    }

    #[must_use]
    pub(crate) const fn has_epic(&self) -> bool {
        self.flags & HAS_EPIC != 0
    }

    #[inline]
    #[must_use]
    pub(crate) fn face_spell_info(&self, face: FaceDefId) -> Option<FaceSpellInfo> {
        self.face_spell_info
            .get(usize::try_from(face.index()).ok()?)
            .copied()
    }

    #[must_use]
    pub(crate) fn card_may_have_mana_ability(&self, card: CardDefId) -> bool {
        usize::try_from(card.index())
            .ok()
            .and_then(|index| self.card_ability_flags.get(index))
            .is_none_or(|flags| flags & CARD_MAY_HAVE_MANA_ABILITY != 0)
    }

    #[must_use]
    pub(crate) fn card_may_have_non_mana_activated_ability(&self, card: CardDefId) -> bool {
        usize::try_from(card.index())
            .ok()
            .and_then(|index| self.card_ability_flags.get(index))
            .is_none_or(|flags| flags & CARD_MAY_HAVE_NON_MANA_ACTIVATED != 0)
    }

    #[must_use]
    pub(crate) fn card_mana_only_tap(&self, card: CardDefId) -> bool {
        usize::try_from(card.index())
            .ok()
            .and_then(|index| self.card_ability_flags.get(index))
            .is_some_and(|flags| flags & CARD_MANA_ONLY_TAP != 0)
    }

    #[must_use]
    pub(crate) fn card_has_non_battlefield_step_trigger(&self, card: CardDefId) -> bool {
        usize::try_from(card.index())
            .ok()
            .and_then(|index| self.card_ability_flags.get(index))
            .is_none_or(|flags| flags & CARD_NON_BATTLEFIELD_STEP_TRIGGER != 0)
    }

    #[must_use]
    pub(crate) fn card_has_non_battlefield_etb_trigger(&self, card: CardDefId) -> bool {
        usize::try_from(card.index())
            .ok()
            .and_then(|index| self.card_ability_flags.get(index))
            .is_none_or(|flags| flags & CARD_NON_BATTLEFIELD_ETB_TRIGGER != 0)
    }

    #[must_use]
    pub(crate) fn card_has_draw_card_trigger(&self, card: CardDefId) -> bool {
        usize::try_from(card.index())
            .ok()
            .and_then(|index| self.card_ability_flags.get(index))
            .is_none_or(|flags| flags & CARD_DRAW_CARD_TRIGGER != 0)
    }

    #[must_use]
    pub(crate) fn card_has_miracle(&self, card: CardDefId) -> bool {
        usize::try_from(card.index())
            .ok()
            .and_then(|index| self.card_ability_flags.get(index))
            .is_none_or(|flags| flags & CARD_HAS_MIRACLE != 0)
    }

    #[must_use]
    pub(crate) fn card_has_non_battlefield_trigger(&self, card: CardDefId) -> bool {
        usize::try_from(card.index())
            .ok()
            .and_then(|index| self.card_ability_flags.get(index))
            .is_none_or(|flags| flags & CARD_NON_BATTLEFIELD_TRIGGER != 0)
    }

    #[must_use]
    pub(crate) fn card_reads_size(&self, card: CardDefId) -> bool {
        usize::try_from(card.index())
            .ok()
            .and_then(|index| self.card_ability_flags.get(index))
            .is_some_and(|flags| flags & CARD_READS_SIZE != 0)
    }

    #[must_use]
    pub(crate) fn card_triggers_on_harm(&self, card: CardDefId) -> bool {
        usize::try_from(card.index())
            .ok()
            .and_then(|index| self.card_ability_flags.get(index))
            .is_some_and(|flags| flags & CARD_TRIGGERS_ON_HARM != 0)
    }
}

fn ability_reads_size(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    ability
        .programs
        .resolution
        .into_iter()
        .chain(ability.programs.condition)
        .chain(ability.programs.continuous.iter().copied())
        .chain(
            ability
                .static_contributions
                .iter()
                .map(|contribution| contribution.program),
        )
        .filter_map(|program| catalog.program(program))
        .any(|program| program.operations.iter().any(operation_compares_size))
}

fn operation_compares_size(operation: &Operation) -> bool {
    use vizier_rules::{QueryKind, RestrictionKind};
    match operation {
        Operation::Query { kind, .. } => {
            matches!(kind, QueryKind::TargetPower | QueryKind::TargetToughness)
        }
        Operation::EmitRestriction { kind, .. } => matches!(
            kind,
            RestrictionKind::DoesNotUntapCreaturePowerAtLeast
                | RestrictionKind::CantBlockAttackerPowerAtLeast
                | RestrictionKind::CantBlockAttackerPowerAtLeastUnlessPaid
                | RestrictionKind::CantBlockAttackerColorPowerAtLeast
                | RestrictionKind::CantBeBlockedByBlockerPowerAtLeast
                | RestrictionKind::CantBeBlockedByLowerPower
                | RestrictionKind::CantBeBlockedByGreaterPower
                | RestrictionKind::CantBeBlockedByBlockerPowerAtMost
                | RestrictionKind::CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand
                | RestrictionKind::CantAttackIfDefenderControlsUntappedCreaturePowerAtLeast
        ),
        Operation::If {
            then_operations,
            else_operations,
            ..
        } => then_operations
            .iter()
            .chain(else_operations)
            .any(operation_compares_size),
        Operation::ForEach { operations, .. }
        | Operation::Simultaneous { operations, .. }
        | Operation::ProposeZoneMoveThen { operations, .. } => {
            operations.iter().any(operation_compares_size)
        }
        _ => false,
    }
}

fn ability_triggers_on_harm(ability: &AbilityDefinition) -> bool {
    ability.trigger.as_ref().is_some_and(|trigger| {
        std::iter::once(trigger.event)
            .chain(trigger.additional_events.iter().copied())
            .any(|event| match event {
                TriggerEventKind::Damage => true,
                TriggerEventKind::ZoneChange => {
                    matches!(
                        trigger.from_zone,
                        Some(AbilityZone::Battlefield | AbilityZone::Any)
                    )
                }
                _ => false,
            })
    })
}

fn scan_catalog_registries(catalog: &DefinitionCatalog) -> u64 {
    let mut flags = 0_u64;
    let keywords = &catalog.registries.keywords;
    if keywords.id_for("Start your engines!").is_some() {
        flags |= HAS_START_YOUR_ENGINES;
    }
    if catalog.registries.supertypes.id_for("Legendary").is_some() {
        flags |= HAS_LEGENDARY;
    }
    if keywords.id_for("Lifelink").is_some() {
        flags |= HAS_LIFELINK;
    }
    if keywords.id_for("Deathtouch").is_some() {
        flags |= HAS_DEATHTOUCH;
    }
    if keywords.id_for("Infect").is_some() || keywords.id_for("Wither").is_some() {
        flags |= HAS_INFECT_OR_WITHER;
    }
    if keywords.id_for("Indestructible").is_some() || keywords.id_for("Umbra armor").is_some() {
        flags |= HAS_DESTRUCTION_PROTECTION;
    }
    if keywords.id_for("Menace").is_some() {
        flags |= HAS_BLOCKER_COUNT_RULES;
    }
    if keywords.id_for("Assist").is_some() {
        flags |= HAS_ASSIST;
    }
    if keywords.id_for("Convoke").is_some() {
        flags |= HAS_CONVOKE;
    }
    if keywords.id_for("Delve").is_some() {
        flags |= HAS_DELVE;
    }
    if keywords.id_for("Improvise").is_some() {
        flags |= HAS_IMPROVISE;
    }
    if keywords.id_for("Phasing").is_some() {
        flags |= HAS_PHASING;
    }
    if keywords.id_for("Epic").is_some() {
        flags |= HAS_EPIC;
    }
    if catalog.registries.subtypes.id_for("Assassin").is_some() {
        flags |= HAS_ASSASSIN_SUBTYPE;
    }
    if catalog.registries.subtypes.id_for("Omen").is_some() {
        flags |= HAS_SPELL_EXIT_SHUFFLE;
    }
    if catalog.registries.card_types.id_for("Plane").is_some()
        || catalog.registries.card_types.id_for("Scheme").is_some()
    {
        flags |= HAS_PLANES_OR_SCHEMES;
    }
    if catalog.programs.has_draw_limits() {
        flags |= HAS_DRAW_REPLACEMENT;
    }
    if catalog
        .cards
        .iter()
        .any(|card| card.layout == Layout::Prepare)
    {
        flags |= HAS_PREPARED;
    }
    if catalog
        .cards
        .iter()
        .any(|card| vizier_content_magic::is_ring_emblem(catalog, card.id))
    {
        flags |= HAS_RING;
    }
    flags
}

fn scan_abilities(catalog: &DefinitionCatalog) -> u64 {
    let mut flags = 0_u64;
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
        if flags & HAS_ENLIST == 0 && vizier_content_magic::is_enlist_keyword(catalog, ability) {
            flags |= HAS_ENLIST;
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
        // The activation of a mana ability triggers "when you do" of that
        // ability (rule 603.12).
        if flags & HAS_MANA_ACTIVATION_TRIGGERS == 0
            && is_mana_ability(ability)
            && catalog
                .linked_ability_with_role(ability.id, vizier_content_magic::REFLEXIVE_LINK_ROLE)
                .is_some()
        {
            flags |= HAS_MANA_ACTIVATION_TRIGGERS;
        }
        if flags & HAS_MANA_DAMAGE == 0
            && is_mana_ability(ability)
            && ability
                .programs
                .resolution
                .and_then(|id| catalog.program(id))
                .is_some_and(|program| {
                    program
                        .required_capabilities
                        .contains(&Capability::DamageProposal)
                })
        {
            flags |= HAS_MANA_DAMAGE;
        }
        if flags & HAS_WATERBEND == 0 && ability_has_waterbend(ability) {
            flags |= HAS_WATERBEND;
        }
        if flags & HAS_PAID_FLASH == 0
            && ability
                .additional_costs
                .iter()
                .any(|cost| matches!(cost, AdditionalCostDefinition::Flash(_)))
        {
            flags |= HAS_PAID_FLASH;
        }
        if let Some(trigger) = ability.trigger.as_ref() {
            flags |= scan_ability_trigger(ability, trigger);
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
    flags
}

fn scan_ability_trigger(
    ability: &AbilityDefinition,
    trigger: &vizier_content_magic::TriggerDefinition,
) -> u64 {
    let mut flags = 0_u64;
    if trigger.observes(TriggerEventKind::FinishVoting) {
        flags |= HAS_VOTE_OBSERVERS;
    }
    if trigger.observes(TriggerEventKind::FinalChapterTriggered) {
        flags |= HAS_FINAL_CHAPTER_OBSERVERS;
    }
    if trigger.observes(TriggerEventKind::DrawCard) {
        flags |= HAS_DRAW_CARD_TRIGGERS;
    }
    if trigger.observes(TriggerEventKind::BecomesTarget) {
        flags |= HAS_WARD_OR_TARGET_TRIGGERS;
    }
    if trigger.observes(TriggerEventKind::LifeChange)
        || trigger.observes(TriggerEventKind::LifeGain)
    {
        flags |= HAS_LIFE_CHANGE_TRIGGERS;
    }
    if trigger.observes(TriggerEventKind::PermanentTapped)
        || trigger.observes(TriggerEventKind::BecomesUntapped)
    {
        flags |= HAS_PERMANENT_TAP_TRIGGERS;
    }
    if trigger.observes(TriggerEventKind::AbilityActivated) {
        flags |= HAS_MANA_ACTIVATION_TRIGGERS;
    }
    if trigger.event == TriggerEventKind::ExertedAsAttacker {
        flags |= HAS_EXERT;
    }
    if trigger.observes(TriggerEventKind::CombatBlock)
        || trigger.observes(TriggerEventKind::BecomesBlocking)
        || trigger.observes(TriggerEventKind::BecomesBlocked)
        || trigger.observes(TriggerEventKind::CreatureBlocks)
    {
        flags |= HAS_BLOCK_TRIGGERS;
        if trigger.subject.observes_block_pairs() {
            flags |= HAS_BLOCK_PAIR_OBSERVERS;
        }
    }
    if trigger.observes(TriggerEventKind::AttackerUnblocked) {
        flags |= HAS_UNBLOCKED_TRIGGERS;
    }
    if trigger.captures == [TriggerCapture::ConspirePaid] {
        flags |= HAS_CONSPIRE;
    }
    if std::iter::once(&trigger.event)
        .chain(&trigger.additional_events)
        .any(|event| {
            matches!(
                event,
                TriggerEventKind::BecomesMonstrous | TriggerEventKind::ClassLevel(_)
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
        if trigger.observes(TriggerEventKind::Damage) {
            flags |= HAS_DAMAGE_TRIGGERS;
        }
        if trigger.observes(TriggerEventKind::StepOrPhase) {
            flags |= HAS_STEP_TRIGGERS;
            if non_battlefield {
                flags |= HAS_NON_BATTLEFIELD_STEP_TRIGGERS;
            }
        }
        if non_battlefield && trigger.observes(TriggerEventKind::ZoneChange) {
            flags |= HAS_NON_BATTLEFIELD_ETB_TRIGGERS;
        }
    }
    flags
}

fn scan_static_restrictions(
    static_restrictions: &CatalogTable<Option<StaticRestriction>>,
) -> (u64, bool, bool) {
    let mut grants_prowl = false;
    let mut grants_freerunning = false;
    let mut flags = 0_u64;
    for entry in static_restrictions {
        let Some(restriction) = entry else {
            continue;
        };
        match restriction {
            StaticRestriction::DamageInterception {
                outcome: vizier_content_magic::StaticDamageOutcome::AsInfect,
                ..
            } => flags |= HAS_INFECT_RECIPIENTS,
            StaticRestriction::SpellRule { changes, .. } => {
                flags |= HAS_STANDING_SPELL_RULES;
                flags |= granted_spell_flags(changes);
                for change in changes {
                    grants_prowl |=
                        matches!(change, SpellChange::GrantAbility(SpellAbility::Prowl(_)));
                    grants_freerunning |= matches!(
                        change,
                        SpellChange::GrantAbility(SpellAbility::Freerunning(_))
                    );
                }
            }
            StaticRestriction::OpponentDiscardToBattlefield { .. } => {
                flags |= HAS_DISCARD_TO_BATTLEFIELD;
            }
            StaticRestriction::EffectDiscardMayTopdeck => flags |= HAS_DISCARD_REPLACEMENT,
            StaticRestriction::ReplaceLifeGainWithDraw
            | StaticRestriction::ReplaceLifeGain { .. }
            | StaticRestriction::PlayersCantGainLife => flags |= HAS_LIFE_REPLACEMENT,
            StaticRestriction::CountRule(body) => {
                if body.rule.event == vizier_rules::CountEvent::FirstTokens {
                    flags |= HAS_FIRST_TOKEN_RULES;
                } else {
                    flags |= HAS_DRAW_REPLACEMENT;
                }
            }
            StaticRestriction::Dredge { .. }
            | StaticRestriction::DrawRule(_)
            | StaticRestriction::ReplaceDrawWithRevealTopCreature
            | StaticRestriction::SkipDrawDuringDrawStep
            | StaticRestriction::OptionalSkipDrawDuringDrawStep
            | StaticRestriction::OptionalSkipDrawStepGainLife { .. }
            | StaticRestriction::RevealedDrawDeniableForLife { .. }
            | StaticRestriction::RevealFirstDraw { .. }
            | StaticRestriction::DrawLimitPerTurn { .. } => flags |= HAS_DRAW_REPLACEMENT,
            StaticRestriction::AuraSacrificeForIndestructible
            | StaticRestriction::CountersReplaceDestruction
            | StaticRestriction::RegeneratesWhenDestroyed => flags |= HAS_DESTRUCTION_PROTECTION,
            StaticRestriction::AttacksEachCombatIfAble
            | StaticRestriction::CantAttackUnlessOtherCreaturesAttack { .. } => {
                flags |= HAS_ATTACK_REQUIREMENTS;
            }
            StaticRestriction::CantBlockUnlessOtherCreaturesBlock { .. }
            | StaticRestriction::CantBlockAttackerPowerAtLeastUnlessPaid { .. } => {
                flags |= HAS_FORCED_BLOCKING;
            }
            StaticRestriction::CantBeBlockedByMoreThanOne
            | StaticRestriction::BlockedOnlyByAll
            | StaticRestriction::CantBeBlockedExceptByThreeOrMore => {
                flags |= HAS_BLOCKER_COUNT_RULES;
            }
            StaticRestriction::DescribedBlock { act, .. }
            | StaticRestriction::Prohibition { act, .. } => flags |= act_flags(*act),
            _ => {}
        }
    }
    (flags, grants_prowl, grants_freerunning)
}

/// The switches that a prohibited or required act needs, whether a
/// restriction or a static operation states it.
fn act_flags(act: ProhibitedAct) -> u64 {
    let mut flags = 0;
    if matches!(act, ProhibitedAct::MayExert) {
        flags |= HAS_EXERT;
    }
    if matches!(
        act,
        ProhibitedAct::GainLife(_) | ProhibitedAct::LoseLife(_) | ProhibitedAct::ChangeLife(_)
    ) {
        flags |= HAS_LIFE_REPLACEMENT;
    }
    if matches!(act, ProhibitedAct::Draw(_)) {
        flags |= HAS_DRAW_REPLACEMENT;
    }
    if matches!(act, ProhibitedAct::EntersUncastExiled) {
        flags |= HAS_UNCAST_ENTRY_EXILE;
    }
    if matches!(
        act,
        ProhibitedAct::AttackedAtMost(_)
            | ProhibitedAct::DemandsAttack { .. }
            | ProhibitedAct::DragsAttackers
            | ProhibitedAct::AttackNeedsCompanion
    ) || matches!(act, ProhibitedAct::DeclaredAtMost(cap) if !cap.blocking)
    {
        flags |= HAS_ATTACK_REQUIREMENTS;
    }
    if matches!(
        act,
        ProhibitedAct::RequireTwoBlockers
            | ProhibitedAct::RequireBlockBy { .. }
            | ProhibitedAct::BlockNeedsCompanion
    ) || matches!(act, ProhibitedAct::DeclaredAtMost(cap) if cap.blocking)
    {
        flags |= HAS_FORCED_BLOCKING;
    }
    flags
}

/// The switches of an operation that becomes a restriction of a permanent at
/// a declaration.
fn restriction_operation_flags(operation: &StaticOperation) -> u64 {
    let mut flags = 0;
    if let StaticOperation::Prohibited(act) | StaticOperation::RequiredCompanion { act, .. } =
        operation
    {
        flags |= act_flags(*act);
    }
    if matches!(
        operation,
        StaticOperation::AttacksEachCombatIfAble
            | StaticOperation::CantAttackUnlessOtherCreaturesAttack { .. }
            | StaticOperation::DraggedAttackers { .. }
    ) {
        flags |= HAS_ATTACK_REQUIREMENTS;
    }
    if matches!(
        operation,
        StaticOperation::CantBlockUnlessOtherCreaturesBlock { .. }
            | StaticOperation::RequiredBlockers { .. }
    ) {
        flags |= HAS_FORCED_BLOCKING;
    }
    flags
}

fn scan_programs(catalog: &DefinitionCatalog, activation_spending: &mut bool) -> u64 {
    let mut flags = 0_u64;
    for program in &catalog.programs {
        if flags & HAS_TOP_EXILE_GRANT == 0 && vizier_rules::is_top_exile_grant(program) {
            flags |= HAS_TOP_EXILE_GRANT;
        }
        flags |= program_grant_flags(program);
        if flags & HAS_SPELL_EXIT_SHUFFLE == 0
            && vizier_rules::resolving_spell_exit(program)
                == Ok(Some(ResolvingSpellExit::LibraryShuffle))
        {
            flags |= HAS_SPELL_EXIT_SHUFFLE;
        }
        if let Ok(operations) = decode_static_operations(program) {
            for operation in &operations {
                if matches!(
                    operation,
                    StaticOperation::GrantActivatedAbilitiesFromPermanent {
                        spend_color: Some(_),
                        ..
                    }
                ) {
                    *activation_spending = true;
                }
                flags |= restriction_operation_flags(operation);
                if matches!(operation, StaticOperation::Toxic { .. }) {
                    flags |= HAS_TOXIC;
                }
                if *operation == StaticOperation::AttacksAlone {
                    flags |= HAS_ATTACK_REQUIREMENTS;
                }
                // Conditional static programs can impose the same
                // per-attacker count limits as the direct restriction table.
                // Their condition is checked later when a declaration is made.
                if matches!(
                    operation,
                    StaticOperation::CantBeBlockedByMoreThanOne
                        | StaticOperation::CantBeBlockedExceptByThreeOrMore
                ) {
                    flags |= HAS_BLOCKER_COUNT_RULES;
                }
                if matches!(
                    operation,
                    StaticOperation::MustBeBlockedIfAble
                        | StaticOperation::MustBeBlockedByAllAble
                        | StaticOperation::MustBeBlockedByAllFlying
                        | StaticOperation::BlocksEachCombatIfAble
                ) {
                    flags |= HAS_FORCED_BLOCKING;
                }
                if crate::state::retained_static::continues_after_departure(operation) {
                    flags |= HAS_LINGERING_STATIC;
                }
            }
        }
    }
    flags
}

fn collect_static_goads(catalog: &DefinitionCatalog) -> Vec<AbilityDefId> {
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
    static_goads
}

fn collect_offering(catalog: &DefinitionCatalog) -> Vec<(ProgramId, AbilityDefId)> {
    let mut offering = catalog
        .abilities
        .iter()
        .flat_map(|ability| {
            ability
                .programs
                .continuous
                .iter()
                .filter(|id| {
                    catalog.program(**id).is_some_and(|program| {
                        vizier_content_magic::decode_contributed_spell_cost_offer(program).is_some()
                    })
                })
                .map(|id| (*id, ability.id))
        })
        .collect::<Vec<_>>();
    offering.sort_unstable();
    offering.dedup_by_key(|(program, _)| *program);
    offering
}

fn build_face_spell_info(
    catalog: &DefinitionCatalog,
    static_restrictions: &CatalogTable<Option<StaticRestriction>>,
    flags: &mut u64,
) -> CatalogTable<FaceSpellInfo> {
    let undaunted = catalog.registries.keywords.id_for("Undaunted");
    let changeling = catalog.registries.keywords.id_for("Changeling");
    let flash_keyword = catalog.registries.keywords.id_for("Flash");
    let snow_supertype = catalog.registries.supertypes.id_for("Snow");
    let basic_supertype = catalog.registries.supertypes.id_for("Basic");
    let legendary_supertype = catalog.registries.supertypes.id_for("Legendary");
    let creature_type = catalog.registries.card_types.id_for("Creature");
    let instant_type = catalog.registries.card_types.id_for("Instant");
    let land_type = catalog.registries.card_types.id_for("Land");
    let basic_land_subtypes = [
        (
            catalog.registries.subtypes.id_for("Plains"),
            crate::state::ManaKind::White,
        ),
        (
            catalog.registries.subtypes.id_for("Island"),
            crate::state::ManaKind::Blue,
        ),
        (
            catalog.registries.subtypes.id_for("Swamp"),
            crate::state::ManaKind::Black,
        ),
        (
            catalog.registries.subtypes.id_for("Mountain"),
            crate::state::ManaKind::Red,
        ),
        (
            catalog.registries.subtypes.id_for("Forest"),
            crate::state::ManaKind::Green,
        ),
    ];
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
    catalog.faces.map(|face| {
        if face.madness_cost.is_some() {
            *flags |= HAS_MADNESS;
        }
        if face.suspend.is_some() {
            *flags |= HAS_SUSPEND;
        }
        if face.miracle_cost.is_some() {
            *flags |= HAS_MIRACLE;
        }
        if face.mutate.is_some() {
            *flags |= HAS_MUTATE;
        }
        if !face.splice.is_empty() {
            *flags |= HAS_SPLICE;
        }
        build_single_face_spell_info(
            catalog,
            static_restrictions,
            face,
            undaunted,
            flash_keyword,
            changeling,
            snow_supertype,
            basic_supertype,
            legendary_supertype,
            creature_type,
            instant_type,
            land_type,
            &basic_land_subtypes,
            &safe_evergreen_keywords,
        )
    })
}

fn additional_cost_has_waterbend(cost: &AdditionalCostDefinition) -> bool {
    match cost {
        AdditionalCostDefinition::Waterbend(_) => true,
        AdditionalCostDefinition::Counted { each, .. } => additional_cost_has_waterbend(each),
        _ => false,
    }
}

fn ability_has_waterbend(ability: &AbilityDefinition) -> bool {
    ability.activation.as_ref().is_some_and(|activation| {
        activation.dynamic_mana_cost == Some(ActivationManaCost::Waterbend)
    }) || ability
        .additional_costs
        .iter()
        .any(additional_cost_has_waterbend)
        || ability
            .mode_choice
            .as_ref()
            .and_then(|choice| choice.branch.as_ref())
            .is_some_and(|branch| match branch {
                CastingBranch::AdditionalCost(form) => form
                    .additional_costs
                    .iter()
                    .any(additional_cost_has_waterbend),
                _ => false,
            })
}

fn has_simple_cast_costs(face: &FaceDefinition) -> bool {
    face.kicker_cost.is_none()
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
        && face.graveyard_discard_permission.is_none()
        && face.mutate.is_none()
        && face.splice.is_empty()
}

#[expect(
    clippy::too_many_arguments,
    reason = "precomputes per-face fast-path flags from resolved registry IDs"
)]
fn build_single_face_spell_info(
    catalog: &DefinitionCatalog,
    static_restrictions: &CatalogTable<Option<StaticRestriction>>,
    face: &FaceDefinition,
    undaunted: Option<vizier_content_magic::KeywordAbilityId>,
    flash_keyword: Option<vizier_content_magic::KeywordAbilityId>,
    changeling: Option<vizier_content_magic::KeywordAbilityId>,
    snow_supertype: Option<vizier_content_magic::SupertypeId>,
    basic_supertype: Option<vizier_content_magic::SupertypeId>,
    legendary_supertype: Option<vizier_content_magic::SupertypeId>,
    creature_type: Option<vizier_content_magic::CardTypeId>,
    instant_type: Option<vizier_content_magic::CardTypeId>,
    land_type: Option<vizier_content_magic::CardTypeId>,
    basic_land_subtypes: &[(
        Option<vizier_content_magic::SubtypeId>,
        crate::state::ManaKind,
    ); 5],
    safe_evergreen_keywords: &[vizier_content_magic::KeywordAbilityId],
) -> FaceSpellInfo {
    let card_def = catalog.card(face.card);
    let is_split = card_def.is_some_and(|card| card.layout == Layout::Split);
    let has_adventure =
        card_def.is_some_and(|card| card.layout == Layout::Adventure && card.faces.len() >= 2);
    let mut spell_ability = None;
    let mut has_self_cost_modifier = false;
    let mut has_affinity_or_undaunted =
        undaunted.is_some_and(|keyword| face.keywords.contains(&keyword));
    let mut has_counted_additional_cost = false;
    let mut has_mana_ability = false;
    let mut mana_ability_count = 0_usize;
    let mut sole_mana_ability = None;
    let has_distinct_printed_ordinals = distinct_printed_ordinals(catalog, &face.abilities);
    // Even without external modifiers, characteristic-defining abilities
    // apply in every zone. Noncreatures lose printed power and toughness.
    let mut has_printed_characteristics = !changeling.is_some_and(|id| face.keywords.contains(&id))
        && ((face.power.is_none() && face.toughness.is_none())
            || creature_type.is_some_and(|id| face.type_line.card_types.contains(&id)));
    let mut has_play_permission = false;
    let mut has_simple_mana_cost = card_def.is_some_and(|card| card.layout == Layout::Normal)
        && !is_split
        && !has_adventure
        && has_simple_cast_costs(face);
    for &id in &face.abilities {
        let Some(ability) = catalog.ability(id) else {
            has_simple_mana_cost = false;
            has_printed_characteristics = false;
            has_play_permission = true;
            continue;
        };
        has_printed_characteristics &= !ability
            .traits
            .contains(&AbilityTrait::CharacteristicDefining);
        has_play_permission |= ability.programs.continuous.iter().any(|id| {
            catalog
                .program(*id)
                .is_none_or(vizier_content_magic::has_static_play_permission)
        });
        if is_mana_ability(ability) {
            has_mana_ability = true;
            mana_ability_count += 1;
            sole_mana_ability = Some(ability);
        }
        let continuous_is_plain_spell_pt = ability.programs.continuous.iter().all(|program_id| {
            catalog.program(*program_id).is_some_and(|program| {
                decode_static_operations(program).is_ok_and(|ops| {
                    !ops.is_empty()
                        && ops.iter().all(|op| {
                            matches!(
                                op,
                                StaticOperation::ModifyPowerToughness { keyword: None, .. }
                                    | StaticOperation::ModifyConstantPowerToughness { .. }
                                    | StaticOperation::ModifyCapturedPowerToughness { .. }
                            )
                        })
                })
            })
        });
        if has_simple_mana_cost
            && (ability.kind != AbilityKind::Spell
                || ability.activation.is_some()
                || ability.trigger.is_some()
                || !ability.additional_costs.is_empty()
                || ability.target_count_cost_increase.is_some()
                || ability.mode_choice.is_some()
                || !continuous_is_plain_spell_pt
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
    let has_fixed_mana_cost = catalog.cost(face.mana_cost).is_some_and(|cost| {
        !cost.symbols.is_empty()
            && cost.symbols.iter().all(|sym| {
                matches!(
                    sym,
                    vizier_content_magic::ManaSymbol::Generic(_)
                        | vizier_content_magic::ManaSymbol::Kind(_)
                )
            })
    });
    let has_spell_targets = spell_ability
        .and_then(|id| catalog.ability(id))
        .is_some_and(|ability| !ability.targets.is_empty());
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
    let is_snow = snow_supertype.is_some_and(|snow| face.type_line.supertypes.contains(&snow));
    let is_creature =
        creature_type.is_some_and(|creature| face.type_line.card_types.contains(&creature));
    let is_land = land_type.is_some_and(|land| face.type_line.card_types.contains(&land));
    let is_basic_land =
        is_land && basic_supertype.is_some_and(|basic| face.type_line.supertypes.contains(&basic));
    let intrinsic_basic_mana = if is_land && face.abilities.is_empty() {
        let mut found = None;
        let mut count = 0_usize;
        for &(subtype, kind) in basic_land_subtypes {
            if subtype.is_some_and(|id| face.type_line.subtypes.contains(&id)) {
                found = Some(kind);
                count += 1;
            }
        }
        (count == 1).then_some(found).flatten()
    } else {
        None
    };
    if intrinsic_basic_mana.is_some() {
        has_mana_ability = true;
    }
    let simple_tap_mana = if card_def.is_some_and(|card| card.layout == Layout::Normal)
        && has_distinct_printed_ordinals
        && mana_ability_count == 1
    {
        sole_mana_ability.and_then(|ability| {
            decode_simple_tap_mana(catalog, ability, is_snow, is_creature, is_basic_land)
        })
    } else if card_def.is_some_and(|card| card.layout == Layout::Normal)
        && let Some(kind) = intrinsic_basic_mana
    {
        Some(SimpleTapMana {
            ordinal: 0,
            kind,
            amount: 1,
            is_snow,
            is_creature,
            is_basic_land,
        })
    } else {
        None
    };
    let can_cast_at_instant_speed = has_instant_timing(
        catalog,
        static_restrictions,
        face,
        instant_type,
        flash_keyword,
    );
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
        has_fixed_mana_cost,
        has_spell_targets,
        is_plain_hand_spell,
        is_plain_land,
        can_cast_at_instant_speed,
        has_distinct_printed_ordinals,
        has_printed_characteristics,
        has_play_permission,
        has_mana_ability,
        plain_mana_value: catalog.cost_mana_value(face.mana_cost, 0),
        simple_tap_mana,
    }
}

fn has_instant_timing(
    catalog: &DefinitionCatalog,
    static_restrictions: &CatalogTable<Option<StaticRestriction>>,
    face: &FaceDefinition,
    instant_type: Option<vizier_content_magic::CardTypeId>,
    flash_keyword: Option<vizier_content_magic::KeywordAbilityId>,
) -> bool {
    instant_type.is_some_and(|instant| face.type_line.card_types.contains(&instant))
        || flash_keyword.is_some_and(|flash| face.keywords.contains(&flash))
        || face.abilities.iter().any(|id| {
            catalog.ability(*id).is_some_and(|ability| {
                ability.programs.continuous.iter().any(|program| {
                    usize::try_from(program.index())
                        .ok()
                        .and_then(|idx| static_restrictions.get(idx))
                        .and_then(Option::as_ref)
                        .is_some_and(|rule| *rule == StaticRestriction::FlashWithCleanupSacrifice)
                })
            })
        })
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
    is_basic_land: bool,
) -> Option<SimpleTapMana> {
    if !ability
        .active_zones
        .zones
        .contains(&AbilityZone::Battlefield)
        || crate::mana_ability_needs_activation(catalog, ability)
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
        is_basic_land,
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
