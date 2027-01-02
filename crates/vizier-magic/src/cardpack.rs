use std::collections::BTreeMap;
#[path = "cardpack_variable_cost.rs"]
mod variable_cost;
use std::fmt;
use std::sync::Arc;

use vizier_content_magic::{
    AbilityDefId, AbilityDefinition, AbilityKind, AbilityTrait, ArtifactError,
    CardCastingRestriction, CardCoverage, CardDeckRestriction, CardDefId, CardDefinition,
    CardTypeId, CatalogError, CatalogTable, DefinitionCatalog, EntryCost, EntryProgram,
    EntryQuestion, EntryValueKind, FaceDefinition, ManaKind as SourceManaKind, ManaSymbol,
    NumberExpr, ProgramId, ReleaseFlags, RulesTextCoverageError, StaticOperation,
    StaticRestriction, TriggerEventKind,
    content_parts::{ClosureHash, LoadedMatchContent, PartsError, ReleaseRoot},
    decode_static_operation, decode_static_restriction, is_entry_event_program,
};
#[cfg(any(test, feature = "compiler"))]
use vizier_content_magic_compiler::{
    CardCompilerInput, CardSource, CatalogCompilationError, CatalogRulesTextPolicy, CompiledCard,
    OracleGrammarCompiler, compile_catalog, compile_inputs, default_ruleset,
};
use vizier_core::{CheckedI64, Hash256};
use vizier_rules::{Program, Ruleset, RulesetError, VerificationReport};

pub type Definition = CardDefinition;

#[derive(Clone)]
pub(crate) enum EntryValueChoice {
    Value(EntryValueKind),
    DifferentBasicLandType,
    /// The two parts of a single public choice of distinct colors.
    ColorPair {
        second: bool,
    },
    /// An offer whose refusal makes the permanent enter tapped.
    Payment(EntryPayment),
    /// The object that a land enters as a copy of, or none (CR 614.12a).
    CopySource,
    /// The player or permanent that an Aura copy enchants, where a player
    /// can be chosen (CR 303.4f). An object choice asks for permanents only.
    CopyHost,
    /// Which of this many printed profiles a copy takes as it enters (rules
    /// 614.12a and 707.5).
    Profile(u32),
    /// The number that a copy of a permanent spell chooses as it enters: its
    /// answer to riot or to a choice of counters (rules 614.12a and 702.136a).
    Stored(vizier_content_magic::StoredIntegerChoice),
}

/// What an entry offer asks of the permanent's controller.
#[derive(Clone)]
pub(crate) enum EntryPayment {
    Life(u32),
    /// An offer that costs nothing.
    Free,
    /// Apply the effect that says tapped after the one that says untapped,
    /// so that the permanent enters tapped (CR 616.1e and 616.1f).
    TappedLast,
    /// Name objects and act on them.
    Objects(std::sync::Arc<vizier_content_magic::EntryObjects>),
    /// Reveal one hand card with any of these subtypes. A subtype that no
    /// card of the pack has is absent.
    Reveal([Option<vizier_content_magic::SubtypeId>; 2]),
    /// Sacrifice this many lands, or the card goes to the graveyard.
    Sacrifice {
        count: u8,
        untapped: bool,
        lands: SacrificedLands,
    },
}

/// Which lands an entry sacrifice names.
#[derive(Clone, Copy)]
pub(crate) enum SacrificedLands {
    Any,
    /// A subtype that no card of the pack has is absent.
    Subtype(Option<vizier_content_magic::SubtypeId>),
}

impl EntryValueChoice {
    /// The value domain of a choice; an offer of a payment has none.
    pub(crate) fn kind(&self) -> Option<EntryValueKind> {
        match self {
            Self::Value(kind) => Some(*kind),
            Self::DifferentBasicLandType => Some(EntryValueKind::BasicLandType),
            Self::ColorPair { .. } => Some(EntryValueKind::Color),
            Self::Payment(_)
            | Self::CopySource
            | Self::CopyHost
            | Self::Profile(_)
            | Self::Stored(_) => None,
        }
    }
}

/// What an optional entry copy offers and how the copied values change.
pub(crate) struct CopyEntryRule {
    /// The effect is offered only while this program holds.
    pub condition: Option<ProgramId>,
    pub pool: vizier_content_magic::EntryCopyPool,
    /// False when the copy keeps the entering object's colors.
    pub copy_colors: bool,
    pub retained_ability: Option<AbilityDefId>,
    /// The definition that holds the listed exceptions (707.9).
    pub exceptions: Option<vizier_content_magic::TokenDefId>,
    /// What the entry does besides the copy.
    pub changes: vizier_content_magic::EntryCopyChanges,
}

#[path = "cardpack_companion.rs"]
mod companion;
pub use companion::CompanionDeckError;
#[path = "cardpack_cost_options.rs"]
mod cost_options;
#[path = "cardpack_phyrexian_cost.rs"]
mod phyrexian_cost;
pub(crate) use phyrexian_cost::CostPaymentOption;
#[path = "cardpack_amplify.rs"]
mod amplify;
#[cfg(test)]
#[path = "cardpack_created_definition_tests.rs"]
mod created_definition_tests;
#[path = "cardpack_devour.rs"]
mod devour;
pub(crate) use devour::EntryTake;
#[path = "cardpack_entry_counter_context.rs"]
pub(crate) mod entry_counter_context;
#[path = "cardpack_entry_counters.rs"]
mod entry_counters;
#[path = "cardpack_entry_exile.rs"]
mod entry_exile;
#[path = "cardpack_entry_integer.rs"]
mod entry_integer;
#[path = "cardpack_extension.rs"]
mod extension;
#[path = "cardpack_flash.rs"]
mod flash;
#[path = "cardpack_load.rs"]
mod load;
#[path = "cardpack_modal_face.rs"]
mod modal_face;
#[cfg(test)]
#[path = "cardpack_node_admission_tests.rs"]
mod node_admission_tests;
#[cfg(test)]
#[path = "cardpack_resolution_tests.rs"]
mod resolution_tests;
#[path = "cardpack_riot.rs"]
mod riot;
#[path = "cardpack_runtime_index.rs"]
pub(crate) mod runtime_index;
#[path = "cardpack_split.rs"]
mod split;
#[path = "cardpack_static_restrictions.rs"]
mod static_restrictions;
#[path = "cardpack_triggers.rs"]
mod triggers;
pub(crate) use triggers::{graveyard_departure_observer, graveyard_zone_observer};
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardPack(Arc<CardPackInner>);

impl std::ops::Deref for CardPack {
    type Target = CardPackInner;

    #[inline]
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

#[doc(hidden)]
#[derive(Debug, PartialEq, Eq)]
pub struct CardPackInner {
    pub(crate) catalog: Arc<DefinitionCatalog>,
    pub(crate) ruleset: Arc<Ruleset>,
    pub(crate) program_verification: Arc<CatalogTable<VerificationReport>>,
    /// What each program encodes as a static restriction, decoded once by
    /// program index; most programs encode none.
    pub(crate) static_restrictions: Arc<CatalogTable<Option<StaticRestriction>>>,
    /// What the programs and abilities of the release turn on.
    pub(crate) flags: ReleaseFlags,
    /// Whether a program can put a hone counter (rule 122.1j). The pack
    /// reads it from the programs, so no artifact holds it.
    pub(crate) hone_counters: bool,
    /// Resolved only for packs whose standing spell rules read this payment.
    pub(crate) treasure_payment: Option<vizier_content_magic::SubtypeId>,
    /// The programs that create an effect of an arrival. A slice of one of
    /// them may have to start again (rule 614.12).
    pub(crate) arrival_programs: Arc<CatalogTable<bool>>,
    pub(crate) runtime_index: Arc<runtime_index::PackRuntimeIndex>,
    /// The release and closure of a pack that holds the cards of one match.
    pub(crate) match_content: Option<(ReleaseRoot, ClosureHash)>,
    pub(crate) graveyard_cast_triggers: triggers::GraveyardTriggers,
    pub(crate) graveyard_entry_triggers: triggers::GraveyardTriggers,
    pub(crate) exile_triggers: triggers::GraveyardTriggers,
    pub(crate) graveyard_watch_triggers: triggers::GraveyardTriggers,
    pub(crate) canonical_hash: Hash256,
    pub(crate) core_types: CoreCardTypes,
    pub(crate) creature_types: Arc<Vec<vizier_content_magic::SubtypeId>>,
    pub(crate) ascend_keyword: Option<vizier_content_magic::KeywordAbilityId>,
    pub(crate) storied_keyword: Option<vizier_content_magic::KeywordAbilityId>,
    pub(crate) retrace_keyword: Option<vizier_content_magic::KeywordAbilityId>,
    pub(crate) aftermath_keyword: Option<vizier_content_magic::KeywordAbilityId>,
    pub(crate) bound_keywords: [Option<vizier_content_magic::KeywordAbilityId>; 2],
    pub(crate) has_phyrexian_costs: bool,
    pub(crate) evaluation_vocabulary: EvaluationVocabulary,
}

/// Pre-resolved keyword and type ids used by leaf evaluation so every leaf
/// skips string registry lookups and vector allocations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EvaluationVocabulary {
    pub(crate) flying: Option<vizier_content_magic::KeywordAbilityId>,
    pub(crate) reach: Option<vizier_content_magic::KeywordAbilityId>,
    pub(crate) fear: Option<vizier_content_magic::KeywordAbilityId>,
    pub(crate) intimidate: Option<vizier_content_magic::KeywordAbilityId>,
    pub(crate) skulk: Option<vizier_content_magic::KeywordAbilityId>,
    pub(crate) walks: [Option<(
        vizier_content_magic::KeywordAbilityId,
        vizier_content_magic::SubtypeId,
    )>; 4],
    pub(crate) combat: [Option<vizier_content_magic::KeywordAbilityId>; 5],
    pub(crate) artifact: Option<CardTypeId>,
    pub(crate) aura: Option<vizier_content_magic::SubtypeId>,
}

impl EvaluationVocabulary {
    fn from_catalog(catalog: &DefinitionCatalog) -> Self {
        use vizier_content_magic::GrantedKeyword;
        let registries = &catalog.registries;
        let keyword = |keyword: GrantedKeyword| registries.keywords.id_for(keyword.oracle_name());
        let walks = [
            (GrantedKeyword::Forestwalk, "Forest"),
            (GrantedKeyword::Islandwalk, "Island"),
            (GrantedKeyword::Mountainwalk, "Mountain"),
            (GrantedKeyword::Swampwalk, "Swamp"),
        ]
        .map(|(walk, subtype)| Some((keyword(walk)?, registries.subtypes.id_for(subtype)?)));
        Self {
            flying: keyword(GrantedKeyword::Flying),
            reach: keyword(GrantedKeyword::Reach),
            fear: keyword(GrantedKeyword::Fear),
            intimidate: keyword(GrantedKeyword::Intimidate),
            skulk: keyword(GrantedKeyword::Skulk),
            walks,
            combat: [
                GrantedKeyword::FirstStrike,
                GrantedKeyword::Trample,
                GrantedKeyword::Indestructible,
                GrantedKeyword::Defender,
                GrantedKeyword::Banding,
            ]
            .map(keyword),
            artifact: registries.card_types.id_for("Artifact"),
            aura: registries.subtypes.id_for("Aura"),
        }
    }
}

/// A program names a counter kind with the constant of its tag. Another use
/// of the same number only costs a game one lookup for each derivation. Work
/// is one walk of the programs when the pack is built.
fn puts_hone_counters(catalog: &DefinitionCatalog) -> bool {
    let tag = vizier_rules::CounterKind::Hone.runtime_tag();
    catalog.programs.iter().any(|program| {
        vizier_content_magic::any_operation(&program.operations, &|operation| {
            matches!(operation, vizier_rules::Operation::ConstInt { value, .. } if *value == tag)
        })
    })
}

/// One walk of the programs when the pack is built.
fn arrival_programs(catalog: &DefinitionCatalog) -> CatalogTable<bool> {
    catalog.programs.map(|program| {
        vizier_content_magic::any_operation(&program.operations, &|operation| {
            matches!(
                operation,
                vizier_rules::Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::EntryContinuousEffect,
                    ..
                }
            )
        })
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CoreCardTypes {
    flagbearer: Option<vizier_content_magic::SubtypeId>,
    creature: Option<CardTypeId>,
    companion_creature_subtypes: [Option<vizier_content_magic::SubtypeId>; 5],
    aura_equipment_subtypes: [Option<vizier_content_magic::SubtypeId>; 2],
    saga: Option<vizier_content_magic::SubtypeId>,
    damageable: [Option<CardTypeId>; 3],
    land: Option<CardTypeId>,
    permanent: [Option<CardTypeId>; 6],
    instant: Option<CardTypeId>,
    sorcery: Option<CardTypeId>,
    kindred: Option<CardTypeId>,
    supertypes: [Option<vizier_content_magic::SupertypeId>; 5],
    spend_keywords: [Option<vizier_content_magic::KeywordAbilityId>; 3],
}

impl CoreCardTypes {
    fn resolve(catalog: &DefinitionCatalog) -> Self {
        Self {
            flagbearer: catalog.registries.subtypes.id_for("Flagbearer"),
            creature: catalog.registries.card_types.id_for("Creature"),
            aura_equipment_subtypes: ["Aura", "Equipment"]
                .map(|name| catalog.registries.subtypes.id_for(name)),
            saga: catalog.registries.subtypes.id_for("Saga"),
            companion_creature_subtypes: ["Cat", "Elemental", "Nightmare", "Dinosaur", "Beast"]
                .map(|name| catalog.registries.subtypes.id_for(name)),
            damageable: ["Creature", "Planeswalker", "Battle"]
                .map(|card_type| catalog.registries.card_types.id_for(card_type)),
            land: catalog.registries.card_types.id_for("Land"),
            permanent: vizier_content_magic::MAGIC_PERMANENT_CARD_TYPES
                .map(|card_type| catalog.registries.card_types.id_for(card_type)),
            instant: catalog.registries.card_types.id_for("Instant"),
            sorcery: catalog.registries.card_types.id_for("Sorcery"),
            kindred: catalog.registries.card_types.id_for("Kindred"),
            supertypes: vizier_content_magic::Supertype::ALL.map(|supertype| {
                catalog
                    .registries
                    .supertypes
                    .id_for(supertype.oracle_name())
            }),
            spend_keywords: ["Devoid", "Flashback", "Freerunning"]
                .map(|name| catalog.registries.keywords.id_for(name)),
        }
    }
}

fn verify_programs(
    catalog: &DefinitionCatalog,
    ruleset: &Ruleset,
) -> Result<Vec<VerificationReport>, CardPackError> {
    #[cfg(any(test, feature = "runtime-profiling"))]
    crate::state::profile::record_programs_verified_at_load(catalog.programs.len());
    catalog
        .programs
        .iter()
        .map(|program| ruleset.verify(program).map_err(CardPackError::Ruleset))
        .collect()
}

fn require_dense_catalog(catalog: &DefinitionCatalog) -> Result<(), CardPackError> {
    if !catalog.has_dense_tables() {
        return Err(CardPackError::Catalog(CatalogError::InvalidReference));
    }
    Ok(())
}

impl CardPack {
    pub(crate) fn snow_type(&self) -> Option<vizier_content_magic::SupertypeId> {
        self.core_types.supertypes[0]
    }

    #[inline]
    pub(crate) fn supertype_id(
        &self,
        supertype: vizier_content_magic::Supertype,
    ) -> Option<vizier_content_magic::SupertypeId> {
        match supertype {
            vizier_content_magic::Supertype::Snow => self.core_types.supertypes[0],
            vizier_content_magic::Supertype::Legendary => self.core_types.supertypes[1],
            vizier_content_magic::Supertype::Basic => self.core_types.supertypes[2],
            vizier_content_magic::Supertype::Ongoing => self.core_types.supertypes[3],
            vizier_content_magic::Supertype::World => self.core_types.supertypes[4],
        }
    }

    #[inline]
    pub(crate) fn kindred_type(&self) -> Option<CardTypeId> {
        self.core_types.kindred
    }

    #[inline]
    pub(crate) fn aura_subtype(&self) -> Option<vizier_content_magic::SubtypeId> {
        self.core_types.aura_equipment_subtypes[0]
    }

    #[inline]
    pub(crate) fn saga_subtype(&self) -> Option<vizier_content_magic::SubtypeId> {
        self.core_types.saga
    }

    #[inline]
    pub(crate) fn spend_keywords(&self) -> [Option<vizier_content_magic::KeywordAbilityId>; 3] {
        self.core_types.spend_keywords
    }

    /// Whether an ability of the release reads the record of exiled cards.
    pub(crate) fn reads_exile_record(&self) -> bool {
        self.runtime_index.reads_exile_record()
    }

    pub(crate) fn has_event_bodies(&self) -> bool {
        self.runtime_index.has_event_bodies()
    }

    pub(crate) fn has_infect_recipients(&self) -> bool {
        self.runtime_index.has_infect_recipients()
    }

    pub(crate) fn has_attachment_information(&self) -> bool {
        self.runtime_index.has_attachment_information()
    }

    pub(crate) fn has_vote_observers(&self) -> bool {
        self.runtime_index.has_vote_observers()
    }

    pub(crate) fn has_final_chapter_observers(&self) -> bool {
        self.runtime_index.has_final_chapter_observers()
    }

    pub(crate) fn has_draw_card_triggers(&self) -> bool {
        self.runtime_index.has_draw_card_triggers()
    }

    pub(crate) fn has_self_cost_reductions(&self) -> bool {
        self.runtime_index.has_self_cost_reductions()
    }

    pub(crate) fn has_standing_spell_rules(&self) -> bool {
        self.runtime_index.has_standing_spell_rules()
    }

    pub(crate) fn states_goad(&self, ability: vizier_content_magic::AbilityDefId) -> bool {
        self.runtime_index.states_goad(ability)
    }

    pub(crate) fn has_goaders(&self) -> bool {
        self.runtime_index.has_goaders()
    }

    pub(crate) fn has_madness(&self) -> bool {
        self.runtime_index.has_madness()
    }

    pub(crate) fn has_discard_to_battlefield(&self) -> bool {
        self.runtime_index.has_discard_to_battlefield()
    }

    pub(crate) fn has_suspend(&self) -> bool {
        self.runtime_index.has_suspend()
    }

    pub(crate) fn has_damage_triggers(&self) -> bool {
        self.runtime_index.has_damage_triggers()
    }

    pub(crate) fn has_step_triggers(&self) -> bool {
        self.runtime_index.has_step_triggers()
    }

    pub(crate) fn has_day_night_init(&self) -> bool {
        self.runtime_index.has_day_night_init()
    }

    pub(crate) fn has_prepared(&self) -> bool {
        self.runtime_index.has_prepared()
    }

    pub(crate) fn has_rooms(&self) -> bool {
        self.runtime_index.has_rooms()
    }

    pub(crate) fn has_start_your_engines(&self) -> bool {
        self.runtime_index.has_start_your_engines()
    }

    pub(crate) fn has_ward_or_target_triggers(&self) -> bool {
        self.runtime_index.has_ward_or_target_triggers()
    }

    pub(crate) fn has_class_or_monstrosity_triggers(&self) -> bool {
        self.runtime_index.has_class_or_monstrosity_triggers()
    }

    pub(crate) fn has_legendary(&self) -> bool {
        self.runtime_index.has_legendary()
    }

    pub(crate) fn has_miracle(&self) -> bool {
        self.runtime_index.has_miracle()
    }

    #[inline]
    pub(crate) fn has_non_battlefield_etb_triggers(&self) -> bool {
        self.runtime_index.has_non_battlefield_etb_triggers()
    }

    #[inline]
    pub(crate) fn has_non_battlefield_step_triggers(&self) -> bool {
        self.runtime_index.has_non_battlefield_step_triggers()
    }

    #[inline]
    pub(crate) fn has_life_change_triggers(&self) -> bool {
        self.runtime_index.has_life_change_triggers()
    }

    #[inline]
    pub(crate) fn has_permanent_tap_triggers(&self) -> bool {
        self.runtime_index.has_permanent_tap_triggers()
    }

    #[inline]
    pub(crate) fn has_mana_activation_triggers(&self) -> bool {
        self.runtime_index.has_mana_activation_triggers()
    }

    #[inline]
    pub(crate) fn has_toxic(&self) -> bool {
        self.runtime_index.has_toxic()
    }

    #[inline]
    pub(crate) fn has_lifelink(&self) -> bool {
        self.runtime_index.has_lifelink()
    }

    #[inline]
    pub(crate) fn has_deathtouch(&self) -> bool {
        self.runtime_index.has_deathtouch()
    }

    #[inline]
    pub(crate) fn has_infect_or_wither(&self) -> bool {
        self.runtime_index.has_infect_or_wither()
    }

    #[inline]
    pub(crate) fn has_enlist(&self) -> bool {
        self.runtime_index.has_enlist()
    }

    #[inline]
    pub(crate) fn has_exert(&self) -> bool {
        self.runtime_index.has_exert()
    }

    #[inline]
    pub(crate) fn has_block_triggers(&self) -> bool {
        self.runtime_index.has_block_triggers()
    }

    #[must_use]
    pub(crate) fn has_block_pair_observers(&self) -> bool {
        self.runtime_index.has_block_pair_observers()
    }

    #[inline]
    pub(crate) fn has_unblocked_triggers(&self) -> bool {
        self.runtime_index.has_unblocked_triggers()
    }

    #[inline]
    pub(crate) fn has_assassin_subtype(&self) -> bool {
        self.runtime_index.has_assassin_subtype()
    }

    #[inline]
    pub(crate) fn has_planes_or_schemes(&self) -> bool {
        self.runtime_index.has_planes_or_schemes()
    }

    #[inline]
    pub(crate) fn has_lingering_static(&self) -> bool {
        self.runtime_index.has_lingering_static()
    }

    #[inline]
    pub(crate) fn has_spell_exit_shuffle(&self) -> bool {
        self.runtime_index.has_spell_exit_shuffle()
    }

    #[inline]
    pub(crate) fn has_discard_replacement(&self) -> bool {
        self.runtime_index.has_discard_replacement()
    }

    #[inline]
    pub(crate) fn has_life_replacement(&self) -> bool {
        self.runtime_index.has_life_replacement()
    }

    #[inline]
    pub(crate) fn has_draw_replacement(&self) -> bool {
        self.runtime_index.has_draw_replacement()
    }

    #[inline]
    pub(crate) fn has_destruction_protection(&self) -> bool {
        self.runtime_index.has_destruction_protection()
    }

    #[inline]
    pub(crate) fn has_attack_requirements(&self) -> bool {
        self.runtime_index.has_attack_requirements()
    }

    #[inline]
    pub(crate) fn has_forced_blocking(&self) -> bool {
        self.runtime_index.has_forced_blocking()
    }

    #[inline]
    pub(crate) fn has_blocker_count_rules(&self) -> bool {
        self.runtime_index.has_blocker_count_rules()
    }

    #[inline]
    pub(crate) fn has_waterbend(&self) -> bool {
        self.runtime_index.has_waterbend()
    }

    #[inline]
    pub(crate) fn has_assist(&self) -> bool {
        self.runtime_index.has_assist()
    }

    #[inline]
    pub(crate) fn has_mutate(&self) -> bool {
        self.runtime_index.has_mutate()
    }

    #[inline]
    pub(crate) fn has_splice(&self) -> bool {
        self.runtime_index.has_splice()
    }

    #[inline]
    pub(crate) fn has_conspire(&self) -> bool {
        self.runtime_index.has_conspire()
    }

    #[inline]
    pub(crate) fn has_uncast_entry_exile(&self) -> bool {
        self.runtime_index.has_uncast_entry_exile()
    }

    #[inline]
    pub(crate) fn has_top_exile_grant(&self) -> bool {
        self.runtime_index.has_top_exile_grant()
    }

    #[inline]
    pub(crate) fn has_mana_damage(&self) -> bool {
        self.runtime_index.has_mana_damage()
    }

    #[inline]
    pub(crate) fn has_ring(&self) -> bool {
        self.runtime_index.has_ring()
    }

    #[inline]
    pub(crate) fn has_paid_flash(&self) -> bool {
        self.runtime_index.has_paid_flash()
    }

    #[inline]
    pub(crate) fn has_convoke(&self) -> bool {
        self.runtime_index.has_convoke()
    }

    #[inline]
    pub(crate) fn has_delve(&self) -> bool {
        self.runtime_index.has_delve()
    }

    #[inline]
    pub(crate) fn has_improvise(&self) -> bool {
        self.runtime_index.has_improvise()
    }

    #[inline]
    pub(crate) fn has_phasing(&self) -> bool {
        self.runtime_index.has_phasing()
    }

    #[inline]
    pub(crate) fn has_epic(&self) -> bool {
        self.runtime_index.has_epic()
    }

    #[inline]
    pub(crate) fn face_spell_info(
        &self,
        face: vizier_content_magic::FaceDefId,
    ) -> Option<runtime_index::FaceSpellInfo> {
        self.runtime_index.face_spell_info(face)
    }

    pub(crate) fn card_may_have_mana_ability(&self, card: CardDefId) -> bool {
        self.runtime_index.card_may_have_mana_ability(card)
    }

    pub(crate) fn card_may_have_non_mana_activated_ability(&self, card: CardDefId) -> bool {
        self.runtime_index
            .card_may_have_non_mana_activated_ability(card)
    }

    pub(crate) fn card_mana_only_tap(&self, card: CardDefId) -> bool {
        self.runtime_index.card_mana_only_tap(card)
    }

    #[inline]
    pub(crate) fn card_has_non_battlefield_step_trigger(&self, card: CardDefId) -> bool {
        self.runtime_index
            .card_has_non_battlefield_step_trigger(card)
    }

    #[inline]
    pub(crate) fn card_has_non_battlefield_etb_trigger(&self, card: CardDefId) -> bool {
        self.runtime_index
            .card_has_non_battlefield_etb_trigger(card)
    }

    #[inline]
    pub(crate) fn card_has_draw_card_trigger(&self, card: CardDefId) -> bool {
        self.runtime_index.card_has_draw_card_trigger(card)
    }

    #[inline]
    pub(crate) fn card_has_miracle(&self, card: CardDefId) -> bool {
        self.runtime_index.card_has_miracle(card)
    }

    #[inline]
    pub(crate) fn card_has_non_battlefield_trigger(&self, card: CardDefId) -> bool {
        self.runtime_index.card_has_non_battlefield_trigger(card)
    }

    #[inline]
    pub(crate) fn card_reads_size(&self, card: CardDefId) -> bool {
        self.runtime_index.card_reads_size(card)
    }

    #[inline]
    pub(crate) fn card_triggers_on_harm(&self, card: CardDefId) -> bool {
        self.runtime_index.card_triggers_on_harm(card)
    }

    /// Compiles newline-delimited card sources through the pinned Oracle Grammar.
    ///
    /// # Errors
    ///
    /// Returns the first source, coverage, characteristic, registry, or
    /// definition-link failure. No partial card pack is returned.
    #[cfg(any(test, feature = "compiler"))]
    pub fn from_json_lines(input: &str) -> Result<Self, CardPackError> {
        let grammar = OracleGrammarCompiler::shared()
            .map_err(|error| CardPackError::OracleGrammar(error.to_string()))?;
        let ruleset = default_ruleset().map_err(CardPackError::Ruleset)?;
        let cards = input
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| {
                grammar
                    .compile_json_line(line, &ruleset)
                    .map_err(CardPackError::Compilation)
            })
            .collect::<Result<Vec<_>, _>>()?;
        Self::from_compiled_cards(&ruleset, cards, None)
    }

    /// Compiles subgame test sources through ordinary cardpack admission.
    #[cfg(test)]
    pub(crate) fn subgame_fixture(input: &str) -> Result<Self, CardPackError> {
        Self::from_json_lines(input)
    }

    /// Compiles already decoded card sources into complete dense definitions.
    ///
    /// This is the typed source boundary for callers that already validated a
    /// structured source format. It does not serialize the facts for a second
    /// source parse.
    ///
    /// # Errors
    ///
    /// Returns the first coverage, characteristic, registry, or
    /// definition-link failure. No partial card pack is returned.
    #[cfg(any(test, feature = "compiler"))]
    pub fn from_sources(sources: Vec<CardSource>) -> Result<Self, CardPackError> {
        Self::from_compiler_inputs(sources.into_iter().map(CardCompilerInput::Oracle).collect())
    }

    /// Compiles a mixture of Oracle-derived and portable typed card inputs.
    ///
    /// # Errors
    ///
    /// Returns the first coverage, characteristic, registry, or link failure.
    #[cfg(any(test, feature = "compiler"))]
    pub fn from_compiler_inputs(inputs: Vec<CardCompilerInput>) -> Result<Self, CardPackError> {
        let ruleset = default_ruleset().map_err(CardPackError::Ruleset)?;
        let cards = compile_inputs(inputs, &ruleset).map_err(CardPackError::from)?;
        Self::from_compiled_cards(&ruleset, cards, None)
    }

    #[cfg(any(test, feature = "compiler"))]
    fn from_compiled_cards(
        base_ruleset: &Ruleset,
        cards: Vec<CompiledCard>,
        canonical_hash: Option<Hash256>,
    ) -> Result<Self, CardPackError> {
        let compiled = compile_catalog(
            base_ruleset,
            cards,
            canonical_hash,
            CatalogRulesTextPolicy::RequireComplete,
        )
        .map_err(CardPackError::from)?;
        Self::from_compiled_catalog(compiled.catalog, compiled.ruleset, compiled.canonical_hash)
    }

    /// Admits a finished catalog from trusted offline compilation.
    ///
    /// The compiler must finish catalog assembly and apply its rendering policy
    /// before calling this typed boundary. The identity is the compiler's
    /// canonical catalog or base/overlay input hash. Untrusted serialized packs
    /// must use [`Self::from_artifact`], which also validates their encoding,
    /// manifests and evidence. This constructor caches one verification report
    /// per program and enforces the same runtime admission gates as artifacts.
    ///
    /// # Errors
    /// Returns the first unsupported capability or invalid program.
    #[doc(hidden)]
    pub fn from_compiled_catalog(
        catalog: DefinitionCatalog,
        ruleset: Ruleset,
        canonical_hash: Hash256,
    ) -> Result<Self, CardPackError> {
        require_dense_catalog(&catalog)?;
        Self::from_release_catalog(catalog, ruleset, canonical_hash)
    }

    /// As [`Self::from_compiled_catalog`], for a catalog that keeps the
    /// reserved IDs of a release, so that its tables may have gaps. An
    /// extension of such a release and an edited copy of its catalog use this.
    ///
    /// # Errors
    /// Returns the first unsupported capability or invalid program.
    #[doc(hidden)]
    pub fn from_release_catalog(
        catalog: DefinitionCatalog,
        ruleset: Ruleset,
        canonical_hash: Hash256,
    ) -> Result<Self, CardPackError> {
        let reports = verify_programs(&catalog, &ruleset)?;
        crate::game::verify_resolution_invocations(&catalog)?;
        let reports = catalog.programs.indices().zip(reports).collect();
        let reports = CatalogTable::from_indexed(reports)
            .map_err(|_| CardPackError::Catalog(CatalogError::InvalidReference))?;
        let flags = ReleaseFlags::of(&catalog);
        Ok(Self::with_verified_programs(
            catalog,
            ruleset,
            canonical_hash,
            reports,
            flags,
        ))
    }

    pub(crate) fn aura_equipment_subtypes(&self) -> [Option<vizier_content_magic::SubtypeId>; 2] {
        self.core_types.aura_equipment_subtypes
    }

    fn with_verified_programs(
        catalog: DefinitionCatalog,
        ruleset: Ruleset,
        canonical_hash: Hash256,
        reports: CatalogTable<VerificationReport>,
        flags: ReleaseFlags,
    ) -> Self {
        let static_restrictions = catalog
            .programs
            .map(|program| decode_static_restriction(program).ok());
        let graveyard = (
            Self::graveyard_cast_index(&catalog, None),
            Self::graveyard_entry_index(&catalog, None),
            Self::graveyard_watch_index(&catalog, None),
            Self::exile_index(&catalog, None),
        );
        Self::assemble(
            catalog,
            ruleset,
            canonical_hash,
            reports,
            static_restrictions,
            flags,
            graveyard,
        )
    }

    fn assemble(
        catalog: DefinitionCatalog,
        ruleset: Ruleset,
        canonical_hash: Hash256,
        reports: CatalogTable<VerificationReport>,
        static_restrictions: CatalogTable<Option<StaticRestriction>>,
        flags: ReleaseFlags,
        (
            graveyard_cast_triggers,
            graveyard_entry_triggers,
            graveyard_watch_triggers,
            exile_triggers,
        ): (
            triggers::GraveyardTriggers,
            triggers::GraveyardTriggers,
            triggers::GraveyardTriggers,
            triggers::GraveyardTriggers,
        ),
    ) -> Self {
        let core_types = CoreCardTypes::resolve(&catalog);
        let creature_types = Arc::new(
            vizier_content_magic::CREATURE_SUBTYPES
                .lines()
                .filter_map(|name| catalog.registries.subtypes.id_for(name))
                .collect(),
        );
        let ascend_keyword = catalog.registries.keywords.id_for("Ascend");
        let storied_keyword = catalog.registries.keywords.id_for("Storied");
        let retrace_keyword = catalog.registries.keywords.id_for("Retrace");
        let aftermath_keyword = catalog.registries.keywords.id_for("Aftermath");
        let hone_counters = puts_hone_counters(&catalog);
        let treasure_payment = static_restrictions.iter().find_map(|entry| {
            if let Some(StaticRestriction::SpellRule {
                predicate: Some(vizier_rules::ObjectPredicate::ManaSpentFrom { .. }),
                ..
            }) = entry
            {
                catalog.registries.subtypes.id_for("Treasure")
            } else {
                None
            }
        });
        let arrival_programs = Arc::new(arrival_programs(&catalog));
        let bound_keywords =
            ["Daybound", "Nightbound"].map(|name| catalog.registries.keywords.id_for(name));
        let has_phyrexian_costs = catalog.costs.iter().any(|cost| {
            cost.symbols
                .iter()
                .any(|symbol| matches!(symbol, ManaSymbol::Phyrexian(_)))
        });
        let evaluation_vocabulary = EvaluationVocabulary::from_catalog(&catalog);
        let runtime_index = Arc::new(runtime_index::PackRuntimeIndex::build(
            &catalog,
            &static_restrictions,
        ));
        Self(Arc::new(CardPackInner {
            graveyard_cast_triggers,
            graveyard_entry_triggers,
            graveyard_watch_triggers,
            exile_triggers,
            catalog: Arc::new(catalog),
            ruleset: Arc::new(ruleset),
            program_verification: Arc::new(reports),
            static_restrictions: Arc::new(static_restrictions),
            flags,
            hone_counters,
            treasure_payment,
            arrival_programs,
            runtime_index,
            match_content: None,
            canonical_hash,
            core_types,
            creature_types,
            bound_keywords,
            has_phyrexian_costs,
            evaluation_vocabulary,
            aftermath_keyword,
            ascend_keyword,
            storied_keyword,
            retrace_keyword,
        }))
    }

    /// Admits the release core and the declared cards of one match.
    ///
    /// The rows keep their release-wide IDs, so the tables have gaps. The
    /// identity of the pack is the release root: a player view carries it, and
    /// it must not tell one player which cards the other declared. The private
    /// state pins the closure hash as well (see [`Self::pinned_hash`]). The
    /// flags are those of the whole release, so a game keeps the same facts as
    /// with the whole pack.
    ///
    /// # Errors
    /// Refuses permanent types and program invocations the engine cannot serve.
    ///
    /// # Panics
    /// Panics if pack construction shares the pack before it is initialized.
    pub fn from_parts(content: LoadedMatchContent) -> Result<Self, CardPackError> {
        let (catalog, ruleset, reports, flags, release, closure) = content.into_parts();
        #[cfg(any(test, feature = "runtime-profiling"))]
        crate::state::profile::record_programs_verified_at_load(catalog.programs.len());
        crate::game::verify_resolution_invocations(&catalog)?;
        let mut pack = Self::with_verified_programs(catalog, ruleset, release.0, reports, flags);
        Arc::get_mut(&mut pack.0)
            .expect("newly constructed pack is uniquely owned")
            .match_content = Some((release, closure));
        Ok(pack)
    }

    /// The release and closure of a pack that holds the cards of one match.
    /// A pack that holds a whole catalog has none.
    #[must_use]
    #[inline]
    pub fn match_content(&self) -> Option<(ReleaseRoot, ClosureHash)> {
        self.match_content
    }

    /// Loads a bounded, immutable, content-addressed cardpack artifact.
    ///
    /// # Errors
    ///
    /// Returns a typed loader failure for malformed, incompatible, corrupt, or
    /// internally inconsistent artifact bytes.
    pub fn from_artifact(bytes: &[u8]) -> Result<Self, CardPackError> {
        let artifact = vizier_content_magic::load_cardpack_with_reports(bytes)
            .map_err(CardPackError::Artifact)?;
        Self::from_validated_artifact(artifact).map(|(pack, _, _)| pack)
    }

    /// Admit the same validated artifact that a caller inspected for source
    /// provenance and presentation metadata, retaining its coverage and manifest.
    /// # Errors
    /// Refuses permanent types and program invocations the engine cannot serve.
    #[doc(hidden)]
    pub fn from_validated_artifact(
        artifact: vizier_content_magic::ValidatedCardPackArtifact,
    ) -> Result<
        (
            Self,
            vizier_content_magic::CardPackManifest,
            vizier_content_magic::CoverageReport,
        ),
        CardPackError,
    > {
        let (loaded, reports) = artifact.into_parts();
        #[cfg(any(test, feature = "runtime-profiling"))]
        crate::state::profile::record_programs_verified_at_load(loaded.catalog.programs.len());
        crate::game::verify_resolution_invocations(&loaded.catalog)?;
        let flags = ReleaseFlags::of(&loaded.catalog);
        let pack = Self::with_verified_programs(
            loaded.catalog,
            loaded.ruleset,
            loaded.artifact_hash,
            reports,
            flags,
        );
        Ok((pack, loaded.manifest, loaded.coverage))
    }

    #[must_use]
    pub fn get(&self, id: CardDefId) -> Option<&CardDefinition> {
        self.catalog.card(id)
    }

    pub(crate) fn physical_card(&self, id: CardDefId) -> Option<&CardDefinition> {
        self.get(id)
            .filter(|card| card.layout != vizier_content_magic::Layout::Emblem)
    }

    #[must_use]
    pub fn allows_unlimited_copies(&self, id: CardDefId) -> Option<bool> {
        Some(
            self.physical_card(id)?
                .deck_restrictions
                .contains(&CardDeckRestriction::UnlimitedCopies),
        )
    }

    #[must_use]
    pub fn requires_ante(&self, id: CardDefId) -> Option<bool> {
        Some(
            self.physical_card(id)?
                .deck_restrictions
                .contains(&CardDeckRestriction::RequiresAnte),
        )
    }

    /// Commander deck-construction eligibility from the card's printed front
    /// face (CR 903.3/903.3a), independent of characteristics during play.
    #[must_use]
    pub fn can_be_commander(&self, id: CardDefId) -> Option<bool> {
        let card = self.physical_card(id)?;
        let face = self.default_face(id)?;
        Some(
            card.deck_restrictions.iter().any(|restriction| {
                *restriction == CardDeckRestriction::CanBeCommander
                    || matches!(restriction, CardDeckRestriction::CommanderPair(pairing)
                        if pairing.eligible)
            }) || (face.type_line.supertypes.iter().any(|id| {
                self.catalog
                    .registries
                    .supertypes
                    .get(*id)
                    .is_some_and(|entry| entry.external_id == "Legendary")
            }) && face.type_line.card_types.iter().any(|id| {
                self.catalog
                    .registries
                    .card_types
                    .get(*id)
                    .is_some_and(|entry| entry.external_id == "Creature")
            })),
        )
    }

    #[must_use]
    pub fn has_casting_restriction(
        &self,
        id: CardDefId,
        restriction: CardCastingRestriction,
    ) -> bool {
        self.get(id)
            .is_some_and(|card| card.casting_restrictions.contains(&restriction))
    }

    #[must_use]
    pub fn id_for_oracle(&self, oracle_id: &str) -> Option<CardDefId> {
        self.catalog.id_for_oracle(oracle_id)
    }

    /// Resolves an exact canonical card name to its dense definition.
    ///
    /// Names are a source-boundary identity. Runtime commands should retain the
    /// returned definition ID instead of repeating string lookup.
    #[must_use]
    pub fn id_for_name(&self, name: &str) -> Option<CardDefId> {
        let id = self.catalog.id_for_name(name)?;
        self.physical_card(id).map(|_| id)
    }

    /// Returns the canonical card name for a definition.
    #[must_use]
    pub fn name_for_definition(&self, id: CardDefId) -> Option<&str> {
        let card = self.catalog.card(id)?;
        self.catalog
            .registries
            .card_names
            .get(card.name)
            .map(|entry| entry.external_id.as_str())
    }

    #[must_use]
    pub fn catalog(&self) -> &DefinitionCatalog {
        &self.catalog
    }

    /// The static restriction `program` encodes, decoded once for the pack.
    #[must_use]
    pub fn static_restriction(&self, program: ProgramId) -> Option<&StaticRestriction> {
        self.static_restrictions
            .get(usize::try_from(program.index()).ok()?)?
            .as_ref()
    }

    /// Whether a draw can be replaced by a rule or a card that one draw at a
    /// time must be asked about.
    #[inline]
    pub(crate) fn has_replaceable_draws(&self) -> bool {
        self.flags.has_replaceable_draws()
    }

    /// Whether a rule reads which draw of a draw step is the first one.
    #[inline]
    pub(crate) fn has_first_draw_exceptions(&self) -> bool {
        self.flags.has_first_draw_exceptions()
    }

    /// Whether a rule changes a number of counters or of tokens.
    #[inline]
    pub(crate) fn has_count_rules(&self) -> bool {
        self.flags.has_count_rules()
    }

    /// Whether a count rule works from a graveyard.
    #[inline]
    pub(crate) fn has_graveyard_count_rules(&self) -> bool {
        self.flags.has_graveyard_count_rules()
    }

    /// Whether a rule can put a body in place of a draw.
    #[inline]
    pub(crate) fn replaces_others_life_gain(&self) -> bool {
        self.flags.replaces_others_life_gain()
    }

    #[inline]
    pub(crate) fn records_spell_damage_sources(&self) -> bool {
        self.flags.records_spell_damage_sources()
    }

    #[inline]
    pub(crate) fn has_draw_bodies(&self) -> bool {
        self.flags.has_draw_bodies()
    }

    /// Whether a counter of this pack changes the power of another object.
    #[inline]
    pub(crate) fn puts_hone_counters(&self) -> bool {
        self.hone_counters
    }

    /// Whether the program creates an effect of an arrival.
    pub(crate) fn creates_arrival_effects(&self, program: ProgramId) -> bool {
        usize::try_from(program.index())
            .ok()
            .and_then(|index| self.arrival_programs.get(index))
            .is_some_and(|creates| *creates)
    }

    /// Whether a condition program guards any static ability of the pack.
    #[must_use]
    #[inline]
    pub(crate) fn guards_static_abilities(&self) -> bool {
        self.flags.guards_static_abilities()
    }

    /// Whether any program of the pack prohibits casting spells or playing
    /// lands by their original expansion.
    #[must_use]
    #[inline]
    pub fn prohibits_expansions(&self) -> bool {
        self.flags.prohibits_expansions()
    }

    /// Below this count no live source in the pack can prohibit another spell.
    #[inline]
    pub(crate) fn minimum_spell_limit(&self) -> Option<u16> {
        self.flags.minimum_spell_limit()
    }

    /// Whether any program of the pack lets mana be spent as another kind;
    /// without one, no permanent can, whatever abilities it is granted.
    #[must_use]
    #[inline]
    pub fn has_static_mana_permissions(&self) -> bool {
        self.flags.has_static_mana_permissions()
    }

    /// Whether any program of the pack modifies a cost.
    #[must_use]
    #[inline]
    pub fn has_static_cost_modifiers(&self) -> bool {
        self.flags.has_static_cost_modifiers()
    }

    #[inline]
    pub(crate) fn has_counted_mana_conditions(&self) -> bool {
        self.flags.has_counted_mana_conditions()
    }

    /// A grant can become live after the qualifying damage, so the presence
    /// of a grant in the catalog enables history even before the spell is cast.
    #[inline]
    pub(crate) fn has_prowl(&self) -> bool {
        self.flags.has_prowl() || self.runtime_index.grants_prowl
    }

    #[inline]
    pub(crate) fn has_epic_spells(&self) -> bool {
        self.flags.has_epic_spells()
    }

    #[inline]
    pub(crate) fn grants_entry_abilities(&self) -> bool {
        self.flags.grants_entry_abilities()
    }

    #[inline]
    pub(crate) fn marks_mana_producers(&self) -> bool {
        self.flags.marks_mana_producers()
    }

    #[must_use]
    pub fn ruleset(&self) -> &Ruleset {
        &self.ruleset
    }

    #[must_use]
    pub(crate) fn verified_program(&self, id: ProgramId) -> Option<(&Program, VerificationReport)> {
        let index = usize::try_from(id.index()).ok()?;
        Some((
            self.catalog.programs.get(index)?,
            *self.program_verification.get(index)?,
        ))
    }

    /// The identity of the content that definition IDs refer to. It is public:
    /// two packs with the cards of different matches of one release share it.
    #[must_use]
    #[inline]
    pub fn canonical_hash(&self) -> Hash256 {
        self.canonical_hash
    }

    /// The identity that the private state of a match pins. It also commits to
    /// the cards that the match declared, so only a host may see it.
    #[must_use]
    pub fn pinned_hash(&self) -> Hash256 {
        self.match_content
            .map_or(self.canonical_hash, |(_, closure)| closure.0)
    }

    #[must_use]
    pub fn default_face(&self, id: CardDefId) -> Option<&FaceDefinition> {
        let card = self.catalog.card(id)?;
        self.catalog.face(card.default_face)
    }

    #[must_use]
    pub fn is_card_type(&self, id: CardDefId, card_type: &str) -> bool {
        let Some(face) = self.default_face(id) else {
            return false;
        };
        let Some(type_id) = self.catalog.registries.card_types.id_for(card_type) else {
            return false;
        };
        face.type_line.card_types.contains(&type_id)
    }

    #[must_use]
    pub fn is_creature(&self, id: CardDefId) -> bool {
        self.has_card_type(id, self.core_types.creature)
    }

    #[must_use]
    #[inline]
    pub(crate) fn creature_type(&self) -> Option<CardTypeId> {
        self.core_types.creature
    }

    #[inline]
    pub(crate) fn instant_type(&self) -> Option<CardTypeId> {
        self.core_types.instant
    }

    #[inline]
    pub(crate) fn sorcery_type(&self) -> Option<CardTypeId> {
        self.core_types.sorcery
    }

    #[inline]
    pub(crate) fn planeswalker_type(&self) -> Option<CardTypeId> {
        self.core_types.damageable[1]
    }

    #[inline]
    pub(crate) fn damageable_types(&self) -> &[Option<CardTypeId>; 3] {
        &self.core_types.damageable
    }

    #[must_use]
    #[inline]
    pub(crate) fn land_type(&self) -> Option<CardTypeId> {
        self.core_types.land
    }

    #[inline]
    pub(crate) fn region_card_type_id(
        &self,
        kind: vizier_content_magic::RegionCardType,
    ) -> Option<CardTypeId> {
        use vizier_content_magic::RegionCardType;
        match kind {
            RegionCardType::Permanent(kind) => self.permanent_type_id(kind),
            RegionCardType::Battle => self.core_types.damageable[2],
            RegionCardType::Instant => self.core_types.instant,
            RegionCardType::Sorcery => self.core_types.sorcery,
        }
    }

    #[inline]
    pub(crate) fn permanent_type_id(
        &self,
        kind: vizier_content_magic::PermanentType,
    ) -> Option<CardTypeId> {
        match kind {
            vizier_content_magic::PermanentType::Artifact => self.core_types.permanent[0],
            vizier_content_magic::PermanentType::Creature => self.core_types.creature,
            vizier_content_magic::PermanentType::Enchantment => self.core_types.permanent[3],
            vizier_content_magic::PermanentType::Land => self.core_types.land,
            vizier_content_magic::PermanentType::Planeswalker => self.planeswalker_type(),
        }
    }

    #[must_use]
    pub fn is_land(&self, id: CardDefId) -> bool {
        self.has_card_type(id, self.core_types.land)
    }

    #[must_use]
    pub fn is_permanent(&self, id: CardDefId) -> bool {
        self.default_face(id).is_some_and(|face| {
            self.core_types
                .permanent
                .iter()
                .flatten()
                .any(|card_type| face.type_line.card_types.contains(card_type))
        })
    }

    #[must_use]
    pub fn is_aura(&self, id: CardDefId) -> bool {
        self.has_subtype(id, "Aura") && self.aura_spell_ability_definition(id).is_some()
    }

    #[must_use]
    pub fn enters_tapped(&self, id: CardDefId) -> bool {
        self.iter_abilities(id)
            .any(|ability| self.always_enters_tapped(ability))
    }

    pub(crate) fn always_enters_tapped(&self, ability: &AbilityDefinition) -> bool {
        ability.programs.condition.is_none()
            && self.replacement_operation(ability) == Some(StaticOperation::EntersTapped)
    }

    /// The condition of an ability whose permanent enters tapped only while
    /// it holds, asked before the permanent moves (rule 614.12).
    pub(crate) fn entry_tap_condition(&self, ability: &AbilityDefinition) -> Option<ProgramId> {
        ability
            .programs
            .condition
            .filter(|_| self.replacement_operation(ability) == Some(StaticOperation::EntersTapped))
    }

    pub(crate) fn entry_tap_conditions(
        &self,
        id: CardDefId,
    ) -> impl Iterator<Item = ProgramId> + '_ {
        self.iter_abilities(id)
            .filter_map(|ability| self.entry_tap_condition(ability))
    }

    pub(crate) fn entry_tap_exceptions(
        &self,
        id: CardDefId,
    ) -> impl Iterator<Item = vizier_content_magic::EntryTapException> + '_ {
        self.iter_abilities(id)
            .filter_map(|ability| self.entry_tap_exception(ability))
    }

    fn entry_tap_exception(
        &self,
        ability: &AbilityDefinition,
    ) -> Option<vizier_content_magic::EntryTapException> {
        use vizier_content_magic::EntryTapException;
        match self.replacement_operation(ability)? {
            StaticOperation::EntersTappedUnlessAnyPlayerLifeAtMost { threshold } => {
                Some(EntryTapException::AnyPlayerLifeAtMost(threshold))
            }
            StaticOperation::EntersTappedUnlessOpponentsAtLeast { minimum } => {
                Some(EntryTapException::OpponentsAtLeast(minimum))
            }
            StaticOperation::EntersTappedUnlessControlledPermanentThreshold(threshold) => {
                Some(EntryTapException::ControlledPermanentThreshold(threshold))
            }
            _ => None,
        }
    }

    #[must_use]
    pub(crate) fn entry_event_programs(
        &self,
        abilities: &[AbilityDefId],
    ) -> Vec<(&Program, VerificationReport)> {
        abilities
            .iter()
            .filter_map(|id| self.catalog.ability(*id))
            .filter_map(|ability| {
                ability
                    .programs
                    .replacement
                    .and_then(|program| self.verified_program(program))
                    .filter(|(program, _)| is_entry_event_program(program))
            })
            .collect()
    }

    /// The abilities that run an operation before their permanent enters.
    pub(crate) fn entry_operation_programs<'a>(
        &'a self,
        abilities: &'a [AbilityDefId],
    ) -> impl Iterator<Item = (&'a vizier_content_magic::AbilityDefinition, ProgramId)> + 'a {
        abilities
            .iter()
            .filter_map(|id| self.catalog.ability(*id))
            .filter_map(|ability| {
                let program = ability.programs.replacement?;
                vizier_content_magic::is_entry_operation_program(self.catalog.program(program)?)
                    .then_some((ability, program))
            })
    }

    pub(crate) fn abilities_enter_tapped(&self, abilities: &[AbilityDefId]) -> bool {
        abilities
            .iter()
            .filter_map(|id| self.catalog.ability(*id))
            .any(|ability| self.always_enters_tapped(ability))
    }

    pub(crate) fn abilities_entry_tap_conditions<'a>(
        &'a self,
        abilities: &'a [AbilityDefId],
    ) -> impl Iterator<Item = ProgramId> + 'a {
        abilities
            .iter()
            .filter_map(|id| self.catalog.ability(*id))
            .filter_map(|ability| self.entry_tap_condition(ability))
    }

    pub(crate) fn abilities_entry_tap_exceptions<'a>(
        &'a self,
        abilities: &'a [AbilityDefId],
    ) -> impl Iterator<Item = vizier_content_magic::EntryTapException> + 'a {
        abilities
            .iter()
            .filter_map(|id| self.catalog.ability(*id))
            .filter_map(|ability| self.entry_tap_exception(ability))
    }

    pub(crate) fn copy_entry(&self, ability_id: AbilityDefId) -> Option<CopyEntryRule> {
        let ability = self.catalog.ability(ability_id)?;
        let StaticOperation::EntersAsCopy {
            pool,
            copy_colors,
            retain_companion_ability,
            changes,
        } = self.replacement_operation(ability)?
        else {
            return None;
        };
        let exceptions = match ability.token_definitions.as_slice() {
            [] => None,
            [definition] => Some(*definition),
            [..] => return None,
        };
        let retained_ability = if retain_companion_ability {
            Some(self.catalog.linked_ability_pair(ability_id).or_else(|| {
                // Older cardpacks stored the quoted payload among printed abilities.
                self.catalog
                    .intrinsic_abilities(ability.owner)?
                    .iter()
                    .copied()
                    .find(|&candidate| {
                        self.catalog
                            .ability(candidate)
                            .and_then(|ability| ability.programs.resolution)
                            .and_then(|program| self.catalog.program(program))
                            .is_some_and(|program| {
                                program.operations.iter().any(|operation| {
                                    matches!(
                                        operation,
                                        vizier_rules::Operation::ApplyAction {
                                            kind: vizier_rules::ActionKind::MayBecomeCopyOfTarget,
                                            ..
                                        }
                                    )
                                })
                            })
                    })
            })?)
        } else {
            None
        };
        Some(CopyEntryRule {
            condition: ability.programs.condition,
            pool,
            changes,
            copy_colors,
            retained_ability,
            exceptions,
        })
    }

    #[must_use]
    pub(crate) fn entry_value_choices(&self, abilities: &[AbilityDefId]) -> Vec<EntryValueChoice> {
        let mut declarations = Vec::new();
        for ability in abilities.iter().filter_map(|id| self.catalog.ability(*id)) {
            let operation = self.replacement_operation(ability);
            if let Some(StaticOperation::EntersChooseValues { choices }) = &operation {
                // The two-slot declaration represents one selection of two
                // types. Keep its scope before joining independent abilities.
                if *choices == [EntryValueKind::Color; 2] {
                    declarations.extend([
                        EntryValueChoice::ColorPair { second: false },
                        EntryValueChoice::ColorPair { second: true },
                    ]);
                    continue;
                }
                let pair = *choices == [EntryValueKind::BasicLandType; 2];
                declarations.extend(choices.iter().enumerate().map(|(index, kind)| {
                    if pair && index == 1 {
                        EntryValueChoice::DifferentBasicLandType
                    } else {
                        EntryValueChoice::Value(*kind)
                    }
                }));
            }
            if let Some(StaticOperation::EntersByProgram(program)) = &operation {
                let pair = program.value_choices() == [EntryValueKind::BasicLandType; 2];
                let mut chosen = 0_usize;
                for question in &program.questions {
                    declarations.push(match question {
                        EntryQuestion::Offer(cost) => {
                            EntryValueChoice::Payment(self.entry_payment(cost))
                        }
                        EntryQuestion::Choice(kind) => {
                            chosen += 1;
                            if pair && chosen == 2 {
                                EntryValueChoice::DifferentBasicLandType
                            } else {
                                EntryValueChoice::Value(*kind)
                            }
                        }
                    });
                }
            }
        }
        declarations
    }

    /// The entry program of each ability that has one, in ability order.
    pub(crate) fn entry_programs(&self, abilities: &[AbilityDefId]) -> Vec<EntryProgram> {
        abilities
            .iter()
            .filter_map(|id| self.catalog.ability(*id))
            .filter_map(|ability| {
                if let Some(StaticOperation::EntersByProgram(program)) =
                    self.replacement_operation(ability)
                {
                    Some(program)
                } else {
                    None
                }
            })
            .collect()
    }

    pub(crate) fn entry_payment(&self, cost: &EntryCost) -> EntryPayment {
        match cost {
            EntryCost::Life(amount) => EntryPayment::Life(*amount),
            EntryCost::Free => EntryPayment::Free,
            EntryCost::Objects(objects) => {
                EntryPayment::Objects(std::sync::Arc::new((**objects).clone()))
            }
            EntryCost::Sacrifice {
                count,
                untapped,
                subtype,
            } => EntryPayment::Sacrifice {
                count: *count,
                untapped: *untapped,
                lands: subtype.as_ref().map_or(SacrificedLands::Any, |name| {
                    SacrificedLands::Subtype(self.catalog.registries.subtypes.id_for(name))
                }),
            },
            EntryCost::Reveal(names) => {
                let mut ids = names
                    .iter()
                    .map(|name| self.catalog.registries.subtypes.id_for(name));
                EntryPayment::Reveal([ids.next().flatten(), ids.next().flatten()])
            }
        }
    }

    #[must_use]
    pub fn entry_characteristics(
        &self,
        id: CardDefId,
    ) -> Option<vizier_content_magic::EntryCharacteristicsChoice> {
        self.profiles_of(self.iter_abilities(id))
    }

    /// The profile choice of these abilities, which a copy may have gained.
    #[must_use]
    pub(crate) fn profile_choice(
        &self,
        abilities: &[AbilityDefId],
    ) -> Option<vizier_content_magic::EntryCharacteristicsChoice> {
        self.profiles_of(abilities.iter().filter_map(|id| self.catalog.ability(*id)))
    }

    fn profiles_of<'a>(
        &self,
        mut abilities: impl Iterator<Item = &'a vizier_content_magic::AbilityDefinition>,
    ) -> Option<vizier_content_magic::EntryCharacteristicsChoice> {
        abilities.find_map(|ability| {
            ability
                .programs
                .replacement
                .and_then(|program| self.catalog.program(program))
                .and_then(|program| {
                    vizier_content_magic::decode_entry_characteristics(program).ok()
                })
                .flatten()
        })
    }

    #[must_use]
    pub fn entry_stored_integer(
        &self,
        id: CardDefId,
    ) -> Option<vizier_content_magic::StoredIntegerChoice> {
        self.entry_integer_for_abilities(
            &self
                .abilities(id)
                .iter()
                .map(|ability| ability.id)
                .collect::<Vec<_>>(),
        )
    }

    pub(crate) fn counter_backed_self_preventions<'a>(
        &'a self,
        abilities: &'a [AbilityDefId],
    ) -> impl Iterator<Item = (AbilityDefId, crate::state::CounterKindId)> + 'a {
        abilities.iter().copied().filter_map(|ability_id| {
            let ability = self.catalog.ability(ability_id)?;
            let operation = ability
                .programs
                .continuous
                .iter()
                .filter_map(|program| self.catalog.program(*program))
                .find_map(|program| decode_static_operation(program).ok())?;
            let StaticOperation::CounterBackedSelfPrevention { counter } = operation else {
                return None;
            };
            let counter = crate::game::source_counter::kind_id(counter);
            Some((ability_id, counter))
        })
    }

    fn replacement_operation(&self, ability: &AbilityDefinition) -> Option<StaticOperation> {
        ability
            .programs
            .replacement
            .and_then(|program| self.catalog.program(program))
            .and_then(|program| decode_static_operation(program).ok())
    }

    /// Whether this card has the Instant card type.
    #[must_use]
    pub fn is_instant(&self, id: CardDefId) -> bool {
        self.has_card_type(id, self.core_types.instant)
    }

    fn has_card_type(&self, id: CardDefId, card_type: Option<CardTypeId>) -> bool {
        self.default_face(id)
            .zip(card_type)
            .is_some_and(|(face, card_type)| face.type_line.card_types.contains(&card_type))
    }

    #[must_use]
    pub fn has_supertype(&self, id: CardDefId, supertype: &str) -> bool {
        let Some(face) = self.default_face(id) else {
            return false;
        };
        face.type_line.supertypes.iter().any(|id| {
            self.catalog
                .registries
                .supertypes
                .get(*id)
                .is_some_and(|entry| entry.external_id == supertype)
        })
    }

    #[must_use]
    pub fn has_subtype(&self, id: CardDefId, subtype: &str) -> bool {
        let Some(face) = self.default_face(id) else {
            return false;
        };
        face.type_line.subtypes.iter().any(|id| {
            self.catalog
                .registries
                .subtypes
                .get(*id)
                .is_some_and(|entry| entry.external_id == subtype)
        })
    }

    #[must_use]
    pub fn has_keyword(&self, id: CardDefId, keyword: &str) -> bool {
        self.default_face(id).is_some_and(|face| {
            face.keywords.iter().any(|id| {
                self.catalog
                    .registries
                    .keywords
                    .get(*id)
                    .is_some_and(|entry| entry.external_id == keyword)
            })
        })
    }

    #[must_use]
    pub fn abilities(&self, id: CardDefId) -> Vec<&AbilityDefinition> {
        self.iter_abilities(id).collect()
    }

    pub(crate) fn iter_abilities(&self, id: CardDefId) -> impl Iterator<Item = &AbilityDefinition> {
        self.default_face(id)
            .into_iter()
            .flat_map(|face| &face.abilities)
            .filter_map(|ability| self.catalog.ability(*ability))
    }

    #[must_use]
    pub fn produced_mana_kinds(&self, id: CardDefId) -> Vec<crate::state::ManaKind> {
        self.default_face(id)
            .and_then(|face| face.produced_mana.as_ref())
            .map_or_else(Vec::new, |kinds| {
                kinds.iter().copied().map(map_mana_kind).collect()
            })
    }

    #[must_use]
    pub fn base_power_toughness(&self, id: CardDefId) -> Option<(i64, i64)> {
        let face = self.default_face(id)?;
        Some((
            constant(face.power.as_ref())?,
            constant(face.toughness.as_ref())?,
        ))
    }

    #[must_use]
    pub fn spell_ability_definition(&self, id: CardDefId) -> Option<&AbilityDefinition> {
        self.spell_ability_definition_for_face(self.get(id)?.default_face)
    }

    #[must_use]
    pub fn aura_spell_ability_definition(&self, id: CardDefId) -> Option<&AbilityDefinition> {
        self.iter_abilities(id).find(|ability| {
            ability.kind == AbilityKind::Spell
                && ability.traits.contains(&AbilityTrait::AuraSpell)
                && ability.targets.len() == 1
        })
    }

    #[must_use]
    pub fn mana_ability_definitions(&self, id: CardDefId) -> Vec<&AbilityDefinition> {
        self.iter_abilities(id)
            .filter(|ability| {
                ability.kind == AbilityKind::Activated
                    && ability.traits.contains(&AbilityTrait::ManaAbility)
                    && ability
                        .activation
                        .as_ref()
                        .is_some_and(|activation| activation.is_mana_ability)
            })
            .collect()
    }

    #[must_use]
    pub fn mana_ability_definition(
        &self,
        card: CardDefId,
        ordinal: u32,
    ) -> Option<&AbilityDefinition> {
        self.mana_ability_definitions(card)
            .into_iter()
            .find(|definition| definition.ordinal == ordinal)
    }

    #[must_use]
    pub fn activated_ability_definitions(&self, id: CardDefId) -> Vec<&AbilityDefinition> {
        self.iter_abilities(id)
            .filter(|ability| {
                ability.kind == AbilityKind::Activated
                    && ability
                        .activation
                        .as_ref()
                        .is_some_and(|activation| !activation.is_mana_ability)
                    && ability.programs.resolution.is_some()
            })
            .collect()
    }

    #[must_use]
    pub fn activated_ability_definition(
        &self,
        card: CardDefId,
        ordinal: u32,
    ) -> Option<&AbilityDefinition> {
        self.activated_ability_definitions(card)
            .into_iter()
            .find(|definition| definition.ordinal == ordinal)
    }

    #[must_use]
    pub fn mana_ability_kind_choices(
        &self,
        card: CardDefId,
        ordinal: u32,
    ) -> Vec<crate::state::ManaKind> {
        self.mana_ability_definition(card, ordinal)
            .and_then(|ability| ability.activation.as_ref())
            .map_or_else(Vec::new, |activation| {
                activation
                    .mana_kind_choices
                    .iter()
                    .copied()
                    .map(map_mana_kind)
                    .collect()
            })
    }

    #[must_use]
    pub fn locked_mana_cost(&self, id: CardDefId) -> Option<Vec<crate::state::ManaRequirement>> {
        let face = self.default_face(id)?;
        self.locked_cost(face.mana_cost, &BTreeMap::new())
    }

    #[must_use]
    pub fn has_variable_mana_cost(&self, id: CardDefId) -> bool {
        self.default_face(id)
            .and_then(|face| self.catalog.cost(face.mana_cost))
            .is_some_and(|cost| {
                cost.symbols
                    .iter()
                    .any(|symbol| matches!(symbol, ManaSymbol::Variable))
            })
    }

    #[must_use]
    pub(crate) fn variable_mana_requirement_index(&self, id: CardDefId) -> Option<usize> {
        let face = self.default_face(id)?;
        self.variable_requirement_index_of(face.mana_cost)
    }

    /// Where the X of one printed cost is among its requirements.
    #[must_use]
    pub(crate) fn variable_requirement_index_of(
        &self,
        cost: vizier_content_magic::CostExprId,
    ) -> Option<usize> {
        self.catalog
            .cost(cost)?
            .symbols
            .iter()
            .position(|symbol| matches!(symbol, ManaSymbol::Variable))
    }

    #[must_use]
    pub fn locked_mana_cost_with_variables(
        &self,
        id: CardDefId,
        variables: &BTreeMap<crate::state::VariableId, crate::state::GameInt>,
    ) -> Option<Vec<crate::state::ManaRequirement>> {
        let face = self.default_face(id)?;
        self.locked_cost(face.mana_cost, variables)
    }

    #[must_use]
    pub fn locked_target_count_cost(
        &self,
        ability: &vizier_content_magic::AbilityDefinition,
        variables: &BTreeMap<crate::state::VariableId, crate::state::GameInt>,
    ) -> Option<Vec<crate::state::ManaRequirement>> {
        self.locked_cost(ability.target_count_cost_increase.as_ref()?.cost, variables)
    }

    #[must_use]
    pub fn mana_value(
        &self,
        face: vizier_content_magic::FaceDefId,
        variables: &BTreeMap<crate::state::VariableId, crate::state::GameInt>,
    ) -> Option<crate::state::GameInt> {
        let chosen_x = variables
            .get(&crate::state::VariableId(0))
            .copied()
            .unwrap_or(CheckedI64::ZERO)
            .get();
        self.catalog
            .face_mana_value(face, chosen_x)
            .map(CheckedI64::new)
    }

    #[must_use]
    pub fn activation_has_variable_mana_cost(&self, ability: &AbilityDefinition) -> bool {
        ability
            .activation
            .as_ref()
            .and_then(|activation| activation.mana_cost)
            .and_then(|cost| self.catalog.cost(cost))
            .is_some_and(|cost| cost.symbols.contains(&ManaSymbol::Variable))
    }

    #[must_use]
    pub fn ability_has_variable_additional_cost(&self, ability: &AbilityDefinition) -> bool {
        ability
            .additional_costs
            .iter()
            .any(variable_cost::has_variable)
    }

    #[must_use]
    pub fn locked_resolution_mana_cost(
        &self,
        ability: &AbilityDefinition,
        choices: &crate::state::StackChoices,
    ) -> Option<Vec<crate::state::ManaRequirement>> {
        match &ability.resolution_payment.as_ref()?.cost {
            vizier_content_magic::ResolutionPaymentCost::Fixed(cost)
            | vizier_content_magic::ResolutionPaymentCost::FixedReflexive { cost, .. } => {
                self.locked_cost(*cost, &BTreeMap::new())
            }
            vizier_content_magic::ResolutionPaymentCost::CostList { mana, .. } => mana.map_or_else(
                || Some(Vec::new()),
                |cost| self.locked_cost(cost, &BTreeMap::new()),
            ),
            vizier_content_magic::ResolutionPaymentCost::AnyAmount => choices
                .variables
                .get(&crate::state::VariableId(0))
                .copied()
                .filter(|amount| *amount >= crate::state::GameInt::ZERO)
                .map(|amount| vec![crate::state::ManaRequirement::Generic(amount)]),
            vizier_content_magic::ResolutionPaymentCost::PerSelectedPermanent { cost, .. } => {
                let per_object = self.locked_cost(*cost, &BTreeMap::new())?;
                let total = per_object
                    .len()
                    .checked_mul(choices.ordered_objects.len())?;
                (total <= usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).then(|| {
                    per_object
                        .into_iter()
                        .cycle()
                        .take(total)
                        .collect::<Vec<_>>()
                })
            }
            vizier_content_magic::ResolutionPaymentCost::PerSourceCounter { cost, .. } => {
                let count =
                    usize::try_from(choices.variables.get(&crate::state::VariableId(0))?.get())
                        .ok()?;
                let per_counter = self.locked_cost(*cost, &BTreeMap::new())?;
                let total = per_counter.len().checked_mul(count)?;
                (total <= usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS))
                    .then(|| per_counter.into_iter().cycle().take(total).collect())
            }
            vizier_content_magic::ResolutionPaymentCost::PerSourceCounterAndLife {
                cost, ..
            } => {
                let count =
                    usize::try_from(choices.variables.get(&crate::state::VariableId(0))?.get())
                        .ok()?;
                let per_counter = self.locked_cost(*cost, &BTreeMap::new())?;
                let total = per_counter.len().checked_mul(count)?;
                (total <= usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS))
                    .then(|| per_counter.into_iter().cycle().take(total).collect())
            }
            vizier_content_magic::ResolutionPaymentCost::DynamicGeneric(_)
            | vizier_content_magic::ResolutionPaymentCost::DiscardCards { .. }
            | vizier_content_magic::ResolutionPaymentCost::MillCards { .. }
            | vizier_content_magic::ResolutionPaymentCost::AnyLife { .. }
            | vizier_content_magic::ResolutionPaymentCost::PlayerCounters { .. }
            | vizier_content_magic::ResolutionPaymentCost::SourceCounters { .. }
            | vizier_content_magic::ResolutionPaymentCost::MoveSelectedPermanents { .. }
            | vizier_content_magic::ResolutionPaymentCost::MoveSelectedCards { .. }
            | vizier_content_magic::ResolutionPaymentCost::FixedPlayerCounters { .. }
            | vizier_content_magic::ResolutionPaymentCost::Life { .. }
            | vizier_content_magic::ResolutionPaymentCost::SourcePowerLife
            | vizier_content_magic::ResolutionPaymentCost::PerSourceCounterLife { .. }
            | vizier_content_magic::ResolutionPaymentCost::PerSourceCounterPlacement { .. }
            | vizier_content_magic::ResolutionPaymentCost::CollectEvidence { .. }
            | vizier_content_magic::ResolutionPaymentCost::AnteTopCardOfLibrary => None,
        }
    }
}

include!("cardpack_life_change.rs");
include!("cardpack_activation.rs");

fn constant(value: Option<&NumberExpr>) -> Option<i64> {
    if let Some(NumberExpr::Constant(value)) = value {
        Some(*value)
    } else {
        None
    }
}

fn number_uses_chosen_x(value: &NumberExpr) -> bool {
    match value {
        NumberExpr::Variable(vizier_content_magic::NumberVariable::ChosenX) => true,
        NumberExpr::Add(left, right) | NumberExpr::Subtract(left, right) => {
            number_uses_chosen_x(left) || number_uses_chosen_x(right)
        }
        NumberExpr::Extension(
            vizier_content_magic::NumberQuery::ControlledCreaturesWithCounterCount(_)
            | vizier_content_magic::NumberQuery::ControllerNonhandSpellsCastThisTurn
            | vizier_content_magic::NumberQuery::ControlledPermanentColorCount
            | vizier_content_magic::NumberQuery::SelectedManaSymbols { .. }
            | vizier_content_magic::NumberQuery::ControlledBasicLandTypeCount
            | vizier_content_magic::NumberQuery::GraveyardCardTypeCount(_)
            | vizier_content_magic::NumberQuery::TimesKicked(_)
            | vizier_content_magic::NumberQuery::ControllerOpponentsAttackedThisCombat
            | vizier_content_magic::NumberQuery::ControllerAttackingCreatureCount
            | vizier_content_magic::NumberQuery::ControlledColoredCreaturesCount(_)
            | vizier_content_magic::NumberQuery::ControllerHandCardCount
            | vizier_content_magic::NumberQuery::ControllerCommanderColorCount
            | vizier_content_magic::NumberQuery::ControlledCreatureCount
            | vizier_content_magic::NumberQuery::AdditionalCostObjectPower
            | vizier_content_magic::NumberQuery::GrantingObjectCounterCount(_)
            | vizier_content_magic::NumberQuery::SourceCounterCount(_),
        )
        | NumberExpr::Constant(_)
        | NumberExpr::Variable(
            vizier_content_magic::NumberVariable::Star
            | vizier_content_magic::NumberVariable::TargetManaValue
            | vizier_content_magic::NumberVariable::ControllerSpeed,
        ) => false,
    }
}

const fn map_state_color(value: SourceManaKind) -> Option<crate::state::Color> {
    use crate::state::Color;

    match value {
        SourceManaKind::White => Some(Color::White),
        SourceManaKind::Blue => Some(Color::Blue),
        SourceManaKind::Black => Some(Color::Black),
        SourceManaKind::Red => Some(Color::Red),
        SourceManaKind::Green => Some(Color::Green),
        SourceManaKind::Colorless => None,
    }
}

pub(crate) const fn map_mana_kind(value: SourceManaKind) -> crate::state::ManaKind {
    match value {
        SourceManaKind::White => crate::state::ManaKind::White,
        SourceManaKind::Blue => crate::state::ManaKind::Blue,
        SourceManaKind::Black => crate::state::ManaKind::Black,
        SourceManaKind::Red => crate::state::ManaKind::Red,
        SourceManaKind::Green => crate::state::ManaKind::Green,
        SourceManaKind::Colorless => crate::state::ManaKind::Colorless,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CardPackError {
    Artifact(ArtifactError),
    Catalog(CatalogError),
    Compilation(Box<CardCoverage>),
    /// A release directory or a list of its cards was refused.
    Content(PartsError),
    EntryCounterOverflow,
    OracleGrammar(String),
    /// A condition asks about a resolving spell or ability, and none exists
    /// when the game reads it.
    UnansweredCondition {
        ability: AbilityDefId,
        program: ProgramId,
    },
    UnsupportedResolutionInvocation {
        ability: AbilityDefId,
        program: ProgramId,
    },
    RulesText(RulesTextCoverageError),
    Ruleset(RulesetError),
}

#[cfg(any(test, feature = "compiler"))]
impl From<CatalogCompilationError> for CardPackError {
    fn from(error: CatalogCompilationError) -> Self {
        match error {
            CatalogCompilationError::Admission(error) => Self::Artifact(error),
            CatalogCompilationError::Catalog(error) => Self::Catalog(error),
            CatalogCompilationError::Compilation(error) => Self::Compilation(error),
            CatalogCompilationError::RulesText(error) => Self::RulesText(error),
            CatalogCompilationError::Ruleset(error) => Self::Ruleset(error),
        }
    }
}

impl fmt::Display for CardPackError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Artifact(error) => write!(formatter, "cardpack artifact: {error}"),
            Self::Catalog(error) => write!(formatter, "cardpack catalog: {error}"),
            Self::Content(error) => write!(formatter, "cardpack content: {error}"),
            Self::Compilation(coverage) => write!(
                formatter,
                "card {} did not compile: {:?}",
                coverage.oracle_id, coverage.diagnostics
            ),
            Self::EntryCounterOverflow => write!(formatter, "entry-counter total overflowed"),
            Self::OracleGrammar(error) => write!(formatter, "cardpack Oracle Grammar: {error}"),
            Self::RulesText(error) => write!(formatter, "cardpack rules text: {error}"),
            Self::UnansweredCondition { ability, program } => write!(
                formatter,
                "unanswered condition query for ability {ability:?}, program {program:?}"
            ),
            Self::UnsupportedResolutionInvocation { ability, program } => write!(
                formatter,
                "unsupported resolution staging for ability {ability:?}, program {program:?}"
            ),
            Self::Ruleset(error) => write!(formatter, "cardpack ruleset: {error}"),
        }
    }
}

impl std::error::Error for CardPackError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Artifact(error) => Some(error),
            Self::Catalog(error) => Some(error),
            Self::Ruleset(error) => Some(error),
            Self::RulesText(error) => Some(error),
            Self::Content(error) => Some(error),
            Self::Compilation(_)
            | Self::EntryCounterOverflow
            | Self::OracleGrammar(_)
            | Self::UnansweredCondition { .. }
            | Self::UnsupportedResolutionInvocation { .. } => None,
        }
    }
}

#[cfg(test)]
#[path = "cardpack_catalog_tests.rs"]
mod tests;

#[cfg(test)]
mod phyrexian_tests {
    #[test]
    fn phyrexian_symbols_retain_independent_mana_and_life_choices() {
        super::phyrexian_cost::each_phyrexian_symbol_has_an_independent_mana_or_life_choice();
    }
}

impl CardPack {
    pub(crate) fn flagbearer_subtype(&self) -> Option<vizier_content_magic::SubtypeId> {
        self.core_types.flagbearer
    }
}

#[path = "cardpack_history_profile.rs"]
mod history_profile;
