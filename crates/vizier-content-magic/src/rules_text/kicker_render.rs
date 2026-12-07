//! Source-blind rendering of the paid-kicker branch and entry triggers.

use super::super::decode::ProgramDecoder;
use super::super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, AbilityZone, DefinitionCatalog, NumberExpr, TargetPredicate,
    TriggerConditionDefinition, TriggerEventKind, TriggerSubject,
};
use vizier_rules::{Operation, ProgramKind, ProposalKind, QueryKind, ValueType};

fn number(value: i64, style: NumberStyle) -> RulesTextToken {
    RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(value),
        style,
    })
}

fn entry_program<'a>(
    catalog: &'a DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<ProgramDecoder<'a>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "kicker entry trigger",
        ))?;
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or(RulesTextErrorKind::InvalidProgramShape("creature type"))?;
    if !face.type_line.card_types.contains(&creature)
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::Source
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.intervening_condition != Some(TriggerConditionDefinition::SourceWasKicked)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "kicker entry contract",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "kicker entry program",
        ))?;
    ProgramDecoder::new(program)
}

pub(super) fn entry_draw(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = entry_program(catalog, face, ability)?;
    let [player, count] = decoder.proposal(ProposalKind::Draw)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape("kicker entry draw"));
    };
    if player.value_type != ValueType::Player || !ability.targets.is_empty() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "kicker entry draw controller",
        ));
    }
    let NumberExpr::Constant(count) = decoder.number(*count)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "kicker entry draw count",
        ));
    };
    Ok(vec![
        RulesTextToken::Text("When this creature enters, if it was kicked, draw ".to_owned()),
        number(count, NumberStyle::Word),
        RulesTextToken::Text(" cards.".to_owned()),
    ])
}

pub(super) fn entry_life(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = entry_program(catalog, face, ability)?;
    let [player, amount] = decoder.proposal(ProposalKind::LifeChange)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape("kicker entry life"));
    };
    if player.value_type != ValueType::Player || !ability.targets.is_empty() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "kicker entry life controller",
        ));
    }
    let NumberExpr::Constant(amount) = decoder.number(*amount)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "kicker entry life amount",
        ));
    };
    Ok(vec![
        RulesTextToken::Text("When this creature enters, if it was kicked, you gain ".to_owned()),
        number(amount, NumberStyle::Digits),
        RulesTextToken::Text(" life.".to_owned()),
    ])
}

pub(super) fn entry_destroy_land(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoder = entry_program(catalog, face, ability)?;
    let [target] = ability.targets.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "kicker entry land target",
        ));
    };
    let land = catalog
        .registries
        .card_types
        .id_for("Land")
        .ok_or(RulesTextErrorKind::InvalidProgramShape("land type"))?;
    if target.predicate != TargetPredicate::PermanentTypes(vec![land])
        || !decoder.destroy_target()?
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "kicker entry destroy land",
        ));
    }
    Ok(vec![RulesTextToken::Text(
        "When this creature enters, if it was kicked, destroy target land.".to_owned(),
    )])
}

fn branch_draw(operations: &[Operation], player: vizier_rules::Register) -> Option<i64> {
    let [
        Operation::ConstInt { out: count, value },
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs,
        },
    ] = operations
    else {
        return None;
    };
    (inputs.as_slice() == [player, *count] && *value > 0).then_some(*value)
}

pub(super) fn spell_draw_instead(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "kicker draw program",
        ))?;
    let [player] = program.parameters.as_slice() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "kicker draw controller",
        ));
    };
    let [
        Operation::Query {
            out: condition,
            kind: QueryKind::SpellWasKicked,
            inputs,
        },
        Operation::If {
            condition: tested,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "kicker draw branch",
        ));
    };
    if program.kind != ProgramKind::Resolution
        || player.value_type != ValueType::Player
        || !inputs.is_empty()
        || condition != tested
        || !ability.targets.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "kicker draw branch contract",
        ));
    }
    let kicked = branch_draw(then_operations.as_slice(), *player)
        .ok_or(RulesTextErrorKind::InvalidProgramShape("kicked draw count"))?;
    let ordinary = branch_draw(else_operations.as_slice(), *player).ok_or(
        RulesTextErrorKind::InvalidProgramShape("ordinary draw count"),
    )?;
    Ok(vec![
        RulesTextToken::Text("Draw ".to_owned()),
        number(ordinary, NumberStyle::Word),
        RulesTextToken::Text(" cards. If this spell was kicked, draw ".to_owned()),
        number(kicked, NumberStyle::Word),
        RulesTextToken::Text(" cards instead.".to_owned()),
    ])
}
