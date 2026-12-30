use super::casting_graveyard_exile;
use crate::oracle_node::{casting::components, context::Lowering};
use crate::{AdditionalCostExtension, AdditionalCostSpec, ManaColor};
use oracle_ir_grammar::model::ir;

fn selection(
    count: ir::Expr,
    color: ir::ManaColor,
    players: ir::PlayerSet,
    from: ir::SequenceEnd,
) -> ir::CostObjectSelection {
    let matching = ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Card,
        scope: ir::ZoneScope::Players {
            players,
            zone: ir::EventZone::Graveyard,
        },
        filter: ir::ObjectFilter::Color(color),
    };
    let ordered = ir::ObjectSet::Take {
        objects: Box::new(matching),
        count,
        from,
    };
    ir::CostObjectSelection {
        choose: None,
        objects: ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Card,
            scope: ir::ZoneScope::Players {
                players: ir::PlayerSet::All,
                zone: ir::EventZone::Graveyard,
            },
            filter: ir::ObjectFilter::InSet(Box::new(ordered)),
        },
    }
}

fn exile(visibility: ir::ExileVisibility) -> ir::MovementDestination {
    ir::MovementDestination::Exile {
        visibility,
        arrival: ir::ExileArrival::default(),
    }
}

fn payer() -> ir::PlayerSet {
    ir::PlayerSet::One(ir::PlayerRef::AbilityController)
}

#[test]
fn ordered_filtered_cost_lowers_through_casting_components() {
    for (number, word, color) in [
        (3_u16, ir::ManaColor::Black, ManaColor::Black),
        (2, ir::ManaColor::Blue, ManaColor::Blue),
    ] {
        let part = ir::CostPart::Move {
            selections: vec![selection(
                ir::Expr::Constant(number.into()),
                word,
                payer(),
                ir::SequenceEnd::Top,
            )],
            destination: exile(ir::ExileVisibility::FaceUp),
        };
        let expected = AdditionalCostExtension::ExileTopColoredCardsFromYourGraveyard {
            count: number,
            color,
            exclude_source: true,
        };
        assert_eq!(
            components::lower(&mut Lowering::default(), &part).unwrap(),
            Some(vec![AdditionalCostSpec::Extension(expected)])
        );
    }
}

#[test]
fn ordered_filtered_cost_rejects_a_different_payment() {
    use ir::ManaColor::{Black, Chosen, Colorless};
    use ir::SequenceEnd::{Bottom, Top};

    let three = || ir::Expr::Constant(3);
    let normal = || selection(three(), Black, payer(), Top);
    let mut chosen = normal();
    chosen.choose = Some(ir::Count::Exactly(three()));
    let mut wrong_zone = normal();
    let ir::ObjectSet::Zone { scope, .. } = &mut wrong_zone.objects else {
        unreachable!()
    };
    *scope = ir::ZoneScope::Players {
        players: ir::PlayerSet::All,
        zone: ir::EventZone::Library,
    };
    let face_up = exile(ir::ExileVisibility::FaceUp);
    for other in [
        selection(three(), Black, payer(), Bottom),
        selection(ir::Expr::Constant(0), Black, payer(), Top),
        selection(ir::Expr::Constant(65536), Black, payer(), Top),
        selection(three(), Black, ir::PlayerSet::All, Top),
        selection(three(), Chosen, payer(), Top),
        selection(three(), Colorless, payer(), Top),
        chosen,
        wrong_zone,
    ] {
        assert!(casting_graveyard_exile(&[other], &face_up).is_none());
    }
    assert!(casting_graveyard_exile(&[normal(), normal()], &face_up).is_none());
    assert!(casting_graveyard_exile(&[normal()], &exile(ir::ExileVisibility::FaceDown)).is_none());
}
