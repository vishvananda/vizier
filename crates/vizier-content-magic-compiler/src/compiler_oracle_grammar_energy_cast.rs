//! Lower a successful exile receipt and the announced spell's energy cost.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use super::super::{Lowered, is_source_entry, single_operation, unannounced};

pub(super) fn lower(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    use ir::{
        Condition, EventZone, Expr::Constant, Instruction, KeywordAction, ObjectFilter, ObjectRef,
        Operation, PlayerRef::AbilityController, PlayerSet::One, ZoneScope,
    };

    if !is_source_entry(event) || !unannounced(announcement) {
        return None;
    }
    let [
        Instruction::Effect {
            operation:
                Operation::Keyword {
                    actor: One(AbilityController),
                    action:
                        KeywordAction::GainEnergy {
                            amount: Constant(gain),
                        },
                },
            ..
        },
        Instruction::If {
            condition:
                Condition::ObjectMatches {
                    object: ObjectRef::Source,
                    filter:
                        ObjectFilter::Cast {
                            by: Some(One(AbilityController)),
                            from:
                                Some(ZoneScope::Players {
                                    zone: EventZone::Hand,
                                    players: One(AbilityController),
                                }),
                        },
                },
            then,
            otherwise,
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    if !otherwise.instructions.is_empty() || u32::try_from(*gain).ok()? == 0 {
        return None;
    }
    let [
        Instruction::Effect {
            result: exile,
            operation:
                Operation::ExileLibraryUntil {
                    actor: AbilityController,
                    library: AbilityController,
                    stop:
                        ir::ExileLibraryStop::Matching {
                            filter: ObjectFilter::Not(excluded),
                            count: Constant(1),
                        },
                },
        },
        Instruction::Optional {
            decider: AbilityController,
            body: cast,
        },
    ] = then.instructions.as_slice()
    else {
        return None;
    };
    if !matches!(excluded.as_ref(), ObjectFilter::CardType(CardType::Land)) {
        return None;
    }
    let Operation::PlayCards {
        actor: One(AbilityController),
        action: ir::CardPlayAction::CastSpell,
        cards: ir::ObjectSet::ExileUntilMatches(receipt),
        count: ir::Count::Exactly(Constant(1)),
        terms,
        group: None,
    } = single_operation(cast)?
    else {
        return None;
    };
    (exile.0 == receipt.0 && announced_energy_cost(terms))
        .then(|| crate::compiler_triggers::entry_energy::gain_then_exile_and_cast(*gain))
}

fn announced_energy_cost(terms: &ir::PlayTerms) -> bool {
    matches!(
        terms,
        ir::PlayTerms {
            limit: None,
            during: None,
            cost: ir::PlayCost::Alternate(ir::Operand::Cost(cost)),
            spend_as: None,
            into_exile: false,
            condition: None,
            effects,
            flash: false,
            may_look: false,
            then: None,
            face_down: None,
            cast_filter: None,
        } if effects.is_empty()
            && matches!(cost.parts.as_slice(), [ir::CostPart::EnergyEqualToOwnManaValue])
    )
}
