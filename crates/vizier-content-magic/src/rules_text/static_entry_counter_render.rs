//! Entry-counter variants share the ordinary source and counter vocabulary.
use super::super::fragments::{TokenBuilder, object_subject};
use super::super::token::{NumberStyle, NumberToken, TermCase};
use super::super::{RulesTextErrorKind, RulesTextToken};
use crate::entry_counter_quantity::{EntryCounterQuantity, EntryCounterQuery};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, NumberExpr, NumberVariable,
    StaticOperation,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    operation: &StaticOperation,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let (counter, count) = match operation {
        StaticOperation::EntersWithCounters { counter, count } => {
            (*counter, NumberExpr::Constant(i64::from(*count)))
        }
        StaticOperation::EntersWithVariableCounters { counter } => {
            (*counter, NumberExpr::Variable(NumberVariable::ChosenX))
        }
        StaticOperation::EntersWithGraveyardCardTypeCounters { .. } => {
            return super::super::undergrowth_render::render(catalog, face, ability);
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "entry counter operation",
            ));
        }
    };
    Ok(super::render_entry_counters(catalog, face, counter, &count))
}

pub(super) fn render_counted(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    quantity: EntryCounterQuantity,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.extend(object_subject(catalog, face, true));
    output.text(" enters with ");
    if quantity.offset > 0 {
        output.text("a number of ");
        output.token(RulesTextToken::Counter(quantity.counter));
        output.text("s on it equal to ");
        output.token(RulesTextToken::Number(NumberToken {
            expression: NumberExpr::Constant(i64::from(quantity.offset)),
            style: NumberStyle::Word,
        }));
        output.text(" plus the number of ");
    } else {
        output.text(quantity.counter.source_article());
        output.token(RulesTextToken::Counter(quantity.counter));
        output.text(" on it for each ");
    }
    match quantity.query {
        EntryCounterQuery::Creatures | EntryCounterQuery::CreaturesWithCounter(_) => {
            output.text(if quantity.offset == 0 {
                "other creature"
            } else {
                "other creatures"
            });
            output.text(" you control");
        }
        EntryCounterQuery::Subtype(subtype) => {
            if quantity.offset > 0 {
                output.text("permanents you control with the subtype ");
            }
            output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
            if quantity.offset == 0 {
                output.text(" you control");
            }
        }
        EntryCounterQuery::CreaturesDiedThisTurn => {
            output.text(if quantity.offset == 0 {
                "creature that died this turn"
            } else {
                "creatures that died this turn"
            });
        }
    }
    if let EntryCounterQuery::CreaturesWithCounter(counter) = quantity.query {
        output.text(" with ");
        output.text(counter.source_article());
        output.token(RulesTextToken::Counter(counter));
        output.text(if quantity.offset == 0 {
            " on it"
        } else {
            " on them"
        });
    }
    output.text(".");
    output.finish()
}
