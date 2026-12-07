use std::collections::BTreeMap;

use crate::{
    AbilityDefinition, AbilitySource, CounterKind, DefinitionCatalog, NumberExpr, TargetPredicate,
};
use vizier_rules::{ActionKind, Operation, ProposalKind, Register};

use super::fragments::{TokenBuilder, target_phrase};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};

struct Shape {
    constants: BTreeMap<u16, i64>,
    counter: Option<[Register; 3]>,
    draw: Option<[Register; 2]>,
    life: Option<[Register; 2]>,
    destroy: bool,
    opponents: bool,
}

impl Shape {
    fn new() -> Self {
        Self {
            constants: BTreeMap::new(),
            counter: None,
            draw: None,
            life: None,
            destroy: false,
            opponents: false,
        }
    }

    fn scan(&mut self, operations: &[Operation], nested: bool) -> Result<(), RulesTextErrorKind> {
        for operation in operations {
            match operation {
                Operation::ConstInt { out, value } => {
                    self.constants.insert(out.index, *value);
                }
                Operation::ProposeEvent { kind, inputs } => match (*kind, inputs.as_slice()) {
                    (ProposalKind::CounterChange, [player, counter, amount])
                        if self.counter.is_none() =>
                    {
                        self.counter = Some([*player, *counter, *amount]);
                        self.opponents = nested;
                    }
                    (ProposalKind::Draw, [player, count]) if self.draw.is_none() => {
                        self.draw = Some([*player, *count]);
                    }
                    (ProposalKind::LifeChange, [player, amount]) if self.life.is_none() => {
                        self.life = Some([*player, *amount]);
                    }
                    _ => {
                        return Err(RulesTextErrorKind::InvalidProgramShape(
                            "player counter proposal",
                        ));
                    }
                },
                Operation::ApplyAction {
                    kind: ActionKind::DestroyObject,
                    ..
                } => {
                    self.destroy = true;
                }
                Operation::ForEach { operations, .. } => self.scan(operations, true)?,
                Operation::If {
                    then_operations,
                    else_operations,
                    ..
                } => {
                    self.scan(then_operations, nested)?;
                    self.scan(else_operations, nested)?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn value(&self, register: Register) -> Result<i64, RulesTextErrorKind> {
        self.constants
            .get(&register.index)
            .copied()
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "player counter constant",
            ))
    }
}

fn word(output: &mut TokenBuilder, amount: i64) {
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(amount),
        style: NumberStyle::Word,
    }));
}

fn counter_phrase(output: &mut TokenBuilder, amount: i64) {
    if amount == 1 {
        output.text("a ");
    } else {
        word(output, amount);
        output.text(" ");
    }
    output.token(RulesTextToken::Counter(CounterKind::Poison));
    output.text(if amount == 1 { "." } else { "s." });
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "player counter resolution",
        ))?;
    let mut shape = Shape::new();
    shape.scan(&program.operations, false)?;
    let [_, kind, count] = shape
        .counter
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "player counter change",
        ))?;
    let amount = shape.value(count)?;
    if CounterKind::from_runtime_tag(shape.value(kind)?) != Some(CounterKind::Poison) || amount <= 0
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "poison counter amount",
        ));
    }
    let targeted = ability.targets.len() == 1;
    let mut output = TokenBuilder::default();
    if shape.destroy {
        let [target] = ability.targets.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape("destroy target"));
        };
        output.text("Destroy target ");
        output.extend(target_phrase(catalog, target)?);
        output.text(". Its controller gets ");
        counter_phrase(&mut output, amount);
    } else if let (Some([_, draw]), Some([_, life])) = (shape.draw, shape.life) {
        let draw = shape.value(draw)?;
        let life = shape.value(life)?;
        if draw <= 0 || life >= 0 {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "draw and life amounts",
            ));
        }
        if targeted {
            if ability.targets[0].predicate != TargetPredicate::Player {
                return Err(RulesTextErrorKind::InvalidProgramShape("target player"));
            }
            output.text("Target player draws ");
            word(&mut output, draw);
            output.text(" cards, loses ");
            output.text((-life).to_string());
            output.text(" life, and gets ");
        } else {
            if !shape.opponents {
                return Err(RulesTextErrorKind::InvalidProgramShape("each opponent"));
            }
            output.text("You draw ");
            word(&mut output, draw);
            output.text(" cards and you lose ");
            output.text((-life).to_string());
            output.text(" life. Each opponent gets ");
        }
        counter_phrase(&mut output, amount);
    } else if targeted {
        output.text("Target player gets ");
        counter_phrase(&mut output, amount);
    } else if shape.opponents {
        output.text("Each opponent gets ");
        counter_phrase(&mut output, amount);
    } else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "player counter recipients",
        ));
    }
    Ok(output.finish())
}
