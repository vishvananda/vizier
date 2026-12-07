use std::collections::BTreeMap;
#[path = "cardpack_variable_cost.rs"]
mod variable_cost;
use std::fmt;
use std::sync::Arc;

use vizier_content_magic::{
    AbilityDefId, AbilityDefinition, AbilityKind, AbilityTrait, ArtifactError,
    CardCastingRestriction, CardCoverage, CardDeckRestriction, CardDefId, CardDefinition,
    CardTypeId, CatalogError, DefinitionCatalog, EntryValueKind, FaceDefinition,
    ManaKind as SourceManaKind, ManaSymbol, NumberExpr, PermanentType, ProgramId,
    RulesTextCoverageError, StaticOperation, StaticRestriction, TriggerEventKind,
    decode_static_cost_modifier, decode_static_mana_permission, decode_static_operation,
    decode_static_restriction, is_entry_event_program,
};
#[cfg(any(test, feature = "compiler"))]
use vizier_content_magic_compiler::{
    CardCompilerInput, CardSource, CatalogCompilationError, CatalogRulesTextPolicy, CompiledCard,
    OracleGrammarCompiler, compile_catalog, compile_inputs, default_ruleset,
};
use vizier_core::{CheckedI64, Hash256};
use vizier_rules::{Program, Ruleset, RulesetError, VerificationReport};

pub type Definition = CardDefinition;

#[derive(Clone, Copy)]
pub(crate) enum EntryValueChoice {
    Value(EntryValueKind),
    DifferentBasicLandType,
}

impl EntryValueChoice {
    pub(crate) fn kind(self) -> EntryValueKind {
        match self {
            Self::Value(kind) => kind,
            Self::DifferentBasicLandType => EntryValueKind::BasicLandType,
        }
    }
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
#[path = "cardpack_devour.rs"]
mod devour;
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
#[path = "cardpack_modal_face.rs"]
mod modal_face;
#[path = "cardpack_permanent_types.rs"]
mod permanent_types;
#[cfg(test)]
#[path = "cardpack_resolution_tests.rs"]
mod resolution_tests;
#[path = "cardpack_riot.rs"]
mod riot;
#[path = "cardpack_split.rs"]
mod split;
#[path = "cardpack_static_restrictions.rs"]
mod static_restrictions;
#[path = "cardpack_triggers.rs"]
mod triggers;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardPack {
    catalog: Arc<DefinitionCatalog>,
    ruleset: Arc<Ruleset>,
    program_verification: Arc<Vec<VerificationReport>>,
    /// What each program encodes as a static restriction, decoded once by
    /// program index; most programs encode none.
    static_restrictions: Arc<Vec<Option<StaticRestriction>>>,
    /// Whether any program prohibits spells or lands by original expansion.
    prohibits_expansions: bool,
    dredge_program: Option<usize>,
    payment_features: PaymentFeatures,
    /// Only catalogs with printed prowl can consume damage-time type history.
    pub(crate) prowl_face: Option<vizier_content_magic::FaceDefId>,
    pub(crate) has_riot: bool,
    canonical_hash: Hash256,
    core_types: CoreCardTypes,
    pub(crate) creature_types: Arc<Vec<vizier_content_magic::SubtypeId>>,
    pub(crate) retrace_keyword: Option<vizier_content_magic::KeywordAbilityId>,
    pub(crate) aftermath_keyword: Option<vizier_content_magic::KeywordAbilityId>,
    pub(crate) bound_keywords: [Option<vizier_content_magic::KeywordAbilityId>; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PaymentFeatures {
    static_mana_permissions: bool,
    static_cost_modifiers: bool,
    counted_mana_conditions: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CoreCardTypes {
    tracks_attack_eligibility: bool,
    tracks_control_acquisition: bool,
    limited_death_observers: bool,
    flagbearer: Option<vizier_content_magic::SubtypeId>,
    creature: Option<CardTypeId>,
    companion_creature_subtypes: [Option<vizier_content_magic::SubtypeId>; 5],
    aura_equipment_subtypes: [Option<vizier_content_magic::SubtypeId>; 2],
    damageable: [Option<CardTypeId>; 3],
    land: Option<CardTypeId>,
    permanent: [Option<CardTypeId>; 6],
    instant: Option<CardTypeId>,
    sorcery: Option<CardTypeId>,
    snow: Option<vizier_content_magic::SupertypeId>,
}

impl CoreCardTypes {
    fn resolve(catalog: &DefinitionCatalog) -> Self {
        Self {
            tracks_attack_eligibility: catalog
                .programs
                .iter()
                .any(|program| crate::game::uses_attack_eligibility(&program.operations)),
            tracks_control_acquisition: catalog.programs.iter().any(|program| {
                crate::game::control_continuity::acquisition::uses_query(&program.operations)
            }),
            limited_death_observers: catalog
                .abilities
                .iter()
                .any(crate::game::trigger_once_each_turn::observes_death),
            flagbearer: catalog.registries.subtypes.id_for("Flagbearer"),
            creature: catalog.registries.card_types.id_for("Creature"),
            aura_equipment_subtypes: ["Aura", "Equipment"]
                .map(|name| catalog.registries.subtypes.id_for(name)),
            companion_creature_subtypes: ["Cat", "Elemental", "Nightmare", "Dinosaur", "Beast"]
                .map(|name| catalog.registries.subtypes.id_for(name)),
            damageable: ["Creature", "Planeswalker", "Battle"]
                .map(|card_type| catalog.registries.card_types.id_for(card_type)),
            land: catalog.registries.card_types.id_for("Land"),
            permanent: vizier_content_magic::MAGIC_PERMANENT_CARD_TYPES
                .map(|card_type| catalog.registries.card_types.id_for(card_type)),
            instant: catalog.registries.card_types.id_for("Instant"),
            sorcery: catalog.registries.card_types.id_for("Sorcery"),
            snow: catalog.registries.supertypes.id_for("Snow"),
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
        self.core_types.snow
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
        permanent_types::verify(&catalog)?;
        let reports = verify_programs(&catalog, &ruleset)?;
        crate::game::verify_resolution_invocations(&catalog)?;
        Ok(Self::with_verified_programs(
            catalog,
            ruleset,
            canonical_hash,
            reports,
        ))
    }

    pub(crate) fn aura_equipment_subtypes(&self) -> [Option<vizier_content_magic::SubtypeId>; 2] {
        self.core_types.aura_equipment_subtypes
    }

    fn with_verified_programs(
        catalog: DefinitionCatalog,
        ruleset: Ruleset,
        canonical_hash: Hash256,
        reports: Vec<VerificationReport>,
    ) -> Self {
        let core_types = CoreCardTypes::resolve(&catalog);
        let creature_types = Arc::new(
            vizier_content_magic::CREATURE_SUBTYPES
                .lines()
                .filter_map(|name| catalog.registries.subtypes.id_for(name))
                .collect(),
        );
        let retrace_keyword = catalog.registries.keywords.id_for("Retrace");
        let aftermath_keyword = catalog.registries.keywords.id_for("Aftermath");
        let bound_keywords =
            ["Daybound", "Nightbound"].map(|name| catalog.registries.keywords.id_for(name));
        let static_restrictions = catalog
            .programs
            .iter()
            .map(|program| decode_static_restriction(program).ok())
            .collect::<Vec<_>>();
        let dredge_program = static_restrictions
            .iter()
            .position(|restriction| matches!(restriction, Some(StaticRestriction::Dredge { .. })));
        let prohibits_expansions = static_restrictions.iter().flatten().any(|restriction| {
            matches!(
                restriction,
                StaticRestriction::CantCastSpellsOrPlayLandsFromOriginalExpansion { .. }
            )
        });
        let has_static_mana_permissions = catalog
            .programs
            .iter()
            .any(|program| decode_static_mana_permission(program).is_ok());
        let prowl_face = catalog
            .faces
            .iter()
            .find(|face| face.prowl_cost.is_some())
            .map(|face| face.id);
        let has_static_cost_modifiers = catalog
            .programs
            .iter()
            .any(|program| decode_static_cost_modifier(program).is_ok());
        let has_counted_mana_conditions = catalog.abilities.iter().any(counted_mana_condition);
        let has_riot = catalog.programs.iter().any(|program| {
            vizier_content_magic::riot::decode(program)
                == Some(vizier_content_magic::StaticOperation::Riot)
        });
        Self {
            catalog: Arc::new(catalog),
            ruleset: Arc::new(ruleset),
            program_verification: Arc::new(reports),
            static_restrictions: Arc::new(static_restrictions),
            prohibits_expansions,
            dredge_program,
            payment_features: PaymentFeatures {
                static_mana_permissions: has_static_mana_permissions,
                static_cost_modifiers: has_static_cost_modifiers,
                counted_mana_conditions: has_counted_mana_conditions,
            },
            prowl_face,
            has_riot,
            canonical_hash,
            core_types,
            creature_types,
            bound_keywords,
            aftermath_keyword,
            retrace_keyword,
        }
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
        permanent_types::verify(&loaded.catalog)?;
        #[cfg(any(test, feature = "runtime-profiling"))]
        crate::state::profile::record_programs_verified_at_load(loaded.catalog.programs.len());
        crate::game::verify_resolution_invocations(&loaded.catalog)?;
        let pack = Self::with_verified_programs(
            loaded.catalog,
            loaded.ruleset,
            loaded.artifact_hash,
            reports,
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
            card.deck_restrictions
                .contains(&CardDeckRestriction::CanBeCommander)
                || (face.type_line.supertypes.iter().any(|id| {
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

    pub(crate) const fn has_dredge(&self) -> bool {
        self.dredge_program.is_some()
    }

    /// Whether any program of the pack prohibits casting spells or playing
    /// lands by their original expansion.
    #[must_use]
    pub const fn prohibits_expansions(&self) -> bool {
        self.prohibits_expansions
    }

    /// Whether any program of the pack lets mana be spent as another kind;
    /// without one, no permanent can, whatever abilities it is granted.
    #[must_use]
    pub const fn has_static_mana_permissions(&self) -> bool {
        self.payment_features.static_mana_permissions
    }

    /// Whether any program of the pack modifies a cost.
    #[must_use]
    pub const fn has_static_cost_modifiers(&self) -> bool {
        self.payment_features.static_cost_modifiers
    }

    pub(crate) const fn has_counted_mana_conditions(&self) -> bool {
        self.payment_features.counted_mana_conditions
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

    #[must_use]
    pub const fn canonical_hash(&self) -> Hash256 {
        self.canonical_hash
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
    pub(crate) const fn creature_type(&self) -> Option<CardTypeId> {
        self.core_types.creature
    }

    pub(crate) const fn instant_type(&self) -> Option<CardTypeId> {
        self.core_types.instant
    }

    pub(crate) const fn sorcery_type(&self) -> Option<CardTypeId> {
        self.core_types.sorcery
    }

    pub(crate) const fn planeswalker_type(&self) -> Option<CardTypeId> {
        self.core_types.damageable[1]
    }

    pub(crate) const fn damageable_types(&self) -> &[Option<CardTypeId>; 3] {
        &self.core_types.damageable
    }

    #[must_use]
    pub(crate) const fn land_type(&self) -> Option<CardTypeId> {
        self.core_types.land
    }

    pub(crate) const fn region_card_type_id(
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

    pub(crate) const fn permanent_type_id(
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
        self.iter_abilities(id).any(|ability| {
            self.replacement_operation(ability) == Some(StaticOperation::EntersTapped)
        })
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

    pub(crate) fn abilities_enter_tapped(&self, abilities: &[AbilityDefId]) -> bool {
        abilities.iter().any(|ability| {
            self.catalog
                .ability(*ability)
                .and_then(|ability| self.replacement_operation(ability))
                == Some(StaticOperation::EntersTapped)
        })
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

    pub(crate) fn copy_entry(
        &self,
        ability_id: AbilityDefId,
    ) -> Option<(
        PermanentType,
        Option<PermanentType>,
        bool,
        Option<AbilityDefId>,
    )> {
        let ability = self.catalog.ability(ability_id)?;
        let StaticOperation::EntersAsCopy {
            permanent_type,
            add_card_type,
            copy_colors,
            retain_companion_ability,
        } = self.replacement_operation(ability)?
        else {
            return None;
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
        Some((permanent_type, add_card_type, copy_colors, retained_ability))
    }

    #[must_use]
    pub(crate) fn entry_value_choices(&self, abilities: &[AbilityDefId]) -> Vec<EntryValueChoice> {
        abilities
            .iter()
            .filter_map(|id| self.catalog.ability(*id))
            .filter_map(|ability| match self.replacement_operation(ability)? {
                StaticOperation::EntersChooseValues { choices } => Some(choices),
                _ => None,
            })
            .flat_map(|choices| {
                // The two-slot declaration represents one selection of two
                // types. Keep its scope before joining independent abilities.
                let pair = choices == [EntryValueKind::BasicLandType; 2];
                choices.into_iter().enumerate().map(move |(index, kind)| {
                    if pair && index == 1 {
                        EntryValueChoice::DifferentBasicLandType
                    } else {
                        EntryValueChoice::Value(kind)
                    }
                })
            })
            .collect()
    }

    #[must_use]
    pub fn entry_characteristics(
        &self,
        id: CardDefId,
    ) -> Option<vizier_content_magic::EntryCharacteristicsChoice> {
        self.iter_abilities(id).find_map(|ability| {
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
        let Some(type_id) = self.catalog.registries.supertypes.id_for(supertype) else {
            return false;
        };
        face.type_line.supertypes.contains(&type_id)
    }

    #[must_use]
    pub fn has_subtype(&self, id: CardDefId, subtype: &str) -> bool {
        let Some(face) = self.default_face(id) else {
            return false;
        };
        let Some(type_id) = self.catalog.registries.subtypes.id_for(subtype) else {
            return false;
        };
        face.type_line.subtypes.contains(&type_id)
    }

    #[must_use]
    pub fn has_keyword(&self, id: CardDefId, keyword: &str) -> bool {
        let Some(keyword_id) = self.catalog.registries.keywords.id_for(keyword) else {
            return false;
        };
        self.catalog
            .card(id)
            .and_then(|card| self.catalog.face(card.default_face))
            .is_some_and(|face| face.keywords.contains(&keyword_id))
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
        self.catalog
            .cost(face.mana_cost)?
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
            | vizier_content_magic::ResolutionPaymentCost::PlayerCounters { .. }
            | vizier_content_magic::ResolutionPaymentCost::SourceCounters { .. }
            | vizier_content_magic::ResolutionPaymentCost::MoveSelectedPermanents { .. }
            | vizier_content_magic::ResolutionPaymentCost::Life { .. }
            | vizier_content_magic::ResolutionPaymentCost::PerSourceCounterLife { .. }
            | vizier_content_magic::ResolutionPaymentCost::PerSourceCounterPlacement { .. }
            | vizier_content_magic::ResolutionPaymentCost::CollectEvidence { .. }
            | vizier_content_magic::ResolutionPaymentCost::AnteTopCardOfLibrary => None,
        }
    }
}

fn counted_mana_condition(ability: &vizier_content_magic::AbilityDefinition) -> bool {
    ability.activation.as_ref().is_some_and(|activation| {
        activation.is_mana_ability
            && activation.conditions.iter().any(|condition| {
                matches!(
                    condition.value,
                    vizier_content_magic::ActivationConditionValue::ActivatorObjectCount(_)
                )
            })
    })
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
    EntryCounterOverflow,
    OracleGrammar(String),
    UnsupportedPermanentType(CardTypeId),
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
            Self::Compilation(coverage) => write!(
                formatter,
                "card {} did not compile: {:?}",
                coverage.oracle_id, coverage.diagnostics
            ),
            Self::EntryCounterOverflow => write!(formatter, "entry-counter total overflowed"),
            Self::OracleGrammar(error) => write!(formatter, "cardpack Oracle Grammar: {error}"),
            Self::UnsupportedPermanentType(card_type) => {
                write!(
                    formatter,
                    "unsupported runtime permanent type: {card_type:?}"
                )
            }
            Self::RulesText(error) => write!(formatter, "cardpack rules text: {error}"),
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
            Self::Compilation(_)
            | Self::EntryCounterOverflow
            | Self::OracleGrammar(_)
            | Self::UnsupportedResolutionInvocation { .. }
            | Self::UnsupportedPermanentType(_) => None,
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
