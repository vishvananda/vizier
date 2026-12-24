use super::ir;
pub(in crate::oracle_node) fn spent_x_creature_choice(operation: &ir::Operation) -> bool {
    use ir::{
        Count, EventZone, Expr::Constant, ObjectFilter, ObjectKind, ObjectSet, Operation,
        PlayerRef::AbilityController, PlayerSet::One,
    };
    use oracle_ir_grammar::model::mtg_types::CardType;
    let Operation::ChooseObjects {
        player: AbilityController,
        objects:
            ObjectSet::Zone {
                kind: ObjectKind::Card,
                scope:
                    ir::ZoneScope::Players {
                        players: One(AbilityController),
                        zone: EventZone::Hand,
                    },
                filter: ObjectFilter::AllOf(filters),
            },
        count: Count::AsManyAsCan(Constant(1)),
        constraints,
    } = operation
    else {
        return false;
    };
    let creature =
        |filter: &ObjectFilter| matches!(filter, ObjectFilter::CardType(CardType::Creature));
    let payable = |filter: &ObjectFilter| {
        matches!(
            filter,
            ObjectFilter::ManaCostPayableWith(ir::ManaOccurrence::SpentOnX)
        )
    };
    constraints.is_empty()
        && matches!(filters.as_slice(), [a, b] if creature(a) && payable(b) || payable(a) && creature(b))
}
