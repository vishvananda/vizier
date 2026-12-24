use super::objects;
use oracle_ir_grammar::model::ir;

/// Read one entry replacement operation without inspecting its neighbors.
pub(super) fn entry_exile_fact(
    operation: &ir::Operation,
    result: u32,
) -> Option<super::bindings::EntryExileFact> {
    use super::bindings::EntryExileFact as Fact;
    if let ir::Operation::ChooseObjects {
        player,
        count,
        objects,
        constraints,
    } = operation
        && matches!(player, ir::PlayerRef::AbilityController)
        && matches!(
            count,
            ir::Count::AsManyAsCan(ir::Expr::CastX(ir::ObjectRef::Source))
        )
        && matches!(
            objects,
            ir::ObjectSet::Zone {
                scope: ir::ZoneScope::Players {
                    players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
                    zone: ir::EventZone::Graveyard
                },
                kind: ir::ObjectKind::Card,
                filter: ir::ObjectFilter::CardType(
                    oracle_ir_grammar::model::mtg_types::CardType::Creature
                )
            }
        )
        && constraints.is_empty()
    {
        return Some(Fact::SelectCreatureCards { result });
    }
    if let ir::Operation::Move {
        objects: ir::ObjectSet::Selected(selection),
        destination:
            ir::MovementDestination::Exile {
                arrival,
                visibility: ir::ExileVisibility::FaceUp,
            },
        qualifiers,
    } = operation
        && arrival.counters.is_empty()
        && arrival.states.is_empty()
        && qualifiers.is_empty()
    {
        return Some(Fact::ExileSelection {
            selection: selection.0,
            result,
        });
    }
    if let ir::Operation::ModifyEvent { change } = operation {
        if matches!(
            change,
            ir::EventChange::SetDestination(ir::Destination::OwnersGraveyard)
        ) {
            return Some(Fact::OwnersGraveyard);
        }
        if let ir::EventChange::Entry(ir::BattlefieldState::CountersOfChoice {
            amount,
            kinds,
            distinct: false,
        }) = change
        {
            let result = objects::entry_exile_receipt(amount, true)?;
            let kinds = kinds
                .iter()
                .map(super::vocabulary::resolved_counter)
                .collect::<Option<Vec<_>>>()?;
            return Some(Fact::EntryCounters { result, kinds });
        }
    }
    None
}
