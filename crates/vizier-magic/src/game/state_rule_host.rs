//! Wires `CardPack` into `vizier_magic_state::StateRuleHost` so cold static
//! condition and graveyard-exile predicates run through the rules evaluator.

use vizier_content_magic::{
    AbilityDefId, DefinitionCatalog, ProgramId, SelectionPredicateDefinition, SubtypeId,
};
use vizier_core::{ObjectId, PlayerId};
use vizier_magic_state::StateRuleHost;
use vizier_magic_state::graveyard_exile_rule::GraveyardExileRule;
use vizier_rules::Program;

use crate::CardPack;
use crate::state::{
    CharacteristicError, CharacteristicRules, CurrentCharacteristics, GameInstanceState,
    MagicState, ObjectReference,
};

impl AsRef<DefinitionCatalog> for CardPack {
    fn as_ref(&self) -> &DefinitionCatalog {
        self.catalog()
    }
}

impl StateRuleHost for CardPack {
    fn creature_types(&self) -> &[SubtypeId] {
        self.creature_types.as_slice()
    }

    fn has_goaders(&self) -> bool {
        CardPack::has_goaders(self)
    }

    fn states_goad(&self, ability: AbilityDefId) -> bool {
        CardPack::states_goad(self, ability)
    }

    fn guard_holds(
        &self,
        state: &MagicState,
        rules: &CharacteristicRules,
        source: ObjectId,
        program: ProgramId,
    ) -> Result<bool, CharacteristicError> {
        super::condition_program::guard_holds(self, state, rules, source, program)
    }

    fn guard_objects(
        &self,
        state: &MagicState,
        rules: &CharacteristicRules,
        source: ObjectId,
        program: ProgramId,
        register: u16,
        include_nonlive: bool,
    ) -> Result<Vec<ObjectReference>, CharacteristicError> {
        super::condition_program::guard_objects(
            self,
            state,
            rules,
            source,
            program,
            register,
            include_nonlive,
        )
    }

    fn guard_count(
        &self,
        state: &MagicState,
        rules: &CharacteristicRules,
        source: ObjectId,
        program: ProgramId,
        register: u16,
    ) -> Result<i64, CharacteristicError> {
        super::condition_program::guard_count(self, state, rules, source, program, register)
    }

    fn count_inline(
        &self,
        state: &MagicState,
        rules: &CharacteristicRules,
        program: &Program,
        register: u16,
        source: ObjectId,
        controller: PlayerId,
    ) -> Result<i64, CharacteristicError> {
        super::condition_program::count_inline(
            self, state, rules, program, register, source, controller,
        )
    }

    fn selector_predicate_holds(
        &self,
        state: &MagicState,
        catalog: &DefinitionCatalog,
        rules: &CharacteristicRules,
        subject: (ObjectId, &CurrentCharacteristics),
        source: (ObjectId, PlayerId),
        definition: &SelectionPredicateDefinition,
    ) -> Result<bool, CharacteristicError> {
        super::static_predicate::selector_predicate_holds(
            self, state, catalog, rules, subject, source, definition,
        )
    }

    fn graveyard_exile_matches(
        &self,
        state: &MagicState,
        catalog: &DefinitionCatalog,
        game: &GameInstanceState,
        rule: &GraveyardExileRule,
        object: ObjectId,
        current: &CurrentCharacteristics,
        on_battlefield: bool,
        is_card: bool,
    ) -> Option<bool> {
        super::graveyard_exile_rule::eval_graveyard_exile_match(
            state,
            catalog,
            game,
            rule,
            object,
            current,
            on_battlefield,
            is_card,
        )
    }
}
