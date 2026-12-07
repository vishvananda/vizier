use crate::{CounterKind, DefinitionCatalog, NumberExpr, StaticContribution, StaticObjectRelation};

use super::{
    RulesTextErrorKind, RulesTextToken, TokenBuilder, append_power_toughness_modifier,
    static_subject,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    contribution: Option<&StaticContribution>,
    counter: CounterKind,
    power: i64,
    toughness: i64,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let selector = contribution.map(|value| &value.selector);
    if selector.is_none_or(|selector| selector.object_relation != StaticObjectRelation::Source) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source counter modifier",
        ));
    }
    let mut output = TokenBuilder::default();
    let (subject, singular) = static_subject(catalog, selector, true)?;
    output.extend(subject);
    output.text(if singular { " gets " } else { " get " });
    append_power_toughness_modifier(
        &mut output,
        NumberExpr::Constant(power),
        NumberExpr::Constant(toughness),
    );
    output.text(" for each ");
    output.token(RulesTextToken::Counter(counter));
    output.text(" your opponents have.");
    Ok(output.finish())
}
