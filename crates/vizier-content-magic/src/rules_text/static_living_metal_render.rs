//! Decode living metal from its ordinary conditional type contribution.
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, CardTypeChangeMode, DefinitionCatalog, PermanentSetCondition,
    PermanentSetPredicate, PermanentSetQuantifier, PermanentType, SourceControllerTurnScope,
    StaticControllerScope, StaticObjectRelation, StaticOperation, StaticSelectorDefinition,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("living metal contribution");
    let [contribution] = ability.static_contributions.as_slice() else {
        return Err(invalid());
    };
    let selector = StaticSelectorDefinition {
        permanent_types: Vec::new(),
        type_match: crate::StaticTypeMatch::Any,
        excluded_permanent_types: Vec::new(),
        subtypes: Vec::new(),
        supertype: None,
        color: None,
        color_negated: false,
        controller: StaticControllerScope::Any,
        tapped: None,
        source_tapped: None,
        object_filter: None,
        attacking: false,
        blocking: false,
        object_relation: StaticObjectRelation::Source,
        predicate: None,
    };
    let condition = PermanentSetCondition {
        negated: false,
        quantifier: PermanentSetQuantifier::AnyPermanent,
        predicate: PermanentSetPredicate {
            source_controller_turn: Some(SourceControllerTurnScope::ActivePlayer),
            ..PermanentSetPredicate::default()
        },
    };
    let program = catalog.program(contribution.program).ok_or_else(invalid)?;
    let operation = crate::decode_static_operation(program).map_err(|_| invalid())?;
    if contribution.selector != selector
        || contribution.condition.as_ref() != Some(&condition)
        || operation
            != (StaticOperation::ChangeSelectedCardTypes {
                card_types: [Some(PermanentType::Creature), None, None, None],
                subtype: None,
                type_change: CardTypeChangeMode::RetainExisting,
            })
    {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text("Living metal".to_owned())])
}
