use super::*;
use vizier_core::{DecisionId, MatchId, PlayerId, StateRevision};
use vizier_magic::{
    MagicCommand, ManaPaymentChoice, PaymentSelection, SimulationAction, SimulationActionKind,
    SimulationPaymentSelection,
};

pub(super) fn life_payment_round_trips_view_action_and_stored_command() {
    let pack = crate::CardPack::from_json_lines(r#"{"oracle_id":"00000000-0000-4000-8000-00000000f912","name":"Generic Wire Cost","layout":"normal","mana_cost":"{B/P}","type_line":"Artifact Creature — Construct","oracle_text":"","power":"1","toughness":"1"}"#).unwrap();
    let definition = pack.id_for_name("Generic Wire Cost").unwrap();
    let engine = crate::MagicEngine::new_puzzle(
        MatchId([19; 16]),
        [19; 32],
        pack,
        &crate::PuzzleSetup {
            life: [20, 20],
            cards: vec![crate::PuzzleCard {
                definition,
                owner: PlayerId(1),
                zone: crate::state::ZoneKind::Hand,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            }],
        },
    )
    .unwrap();
    let mut view = engine.project(PlayerId(1));
    view.payment = Some(crate::VisibleManaPaymentDecision {
        assist_players: Vec::new(),
        assist_maximum: None,
        phyrexian_life_available: true.into(),
        alternative_life_cost: None,
        allow_standalone_mana_activation: false,
        teamwork_available: false.into(),
        kicker_available: false,
        second_kicker_available: false,
        replicate_available: Vec::new(),
        bargain_available: false.into(),
        buyback_available: false.into(),
        id: DecisionId(3),
        revision: StateRevision(4),
        subject: PlayerId(1),
        authority: PlayerId(1),
        cancelable: true,
        prompt: "Pay costs".to_owned(),
        remaining: Vec::new(),
        sources: Vec::new(),
        sacrifices: Vec::new(),
        auto_pay_available: false,
        suggested_sources: Vec::new(),
        floating: Vec::new(),
    });
    assert_eq!(decode_view(encode_view(&view, 1)).unwrap(), view);
    let command = MagicCommand::ChoosePayment {
        decision_id: DecisionId(3),
        decision_revision: StateRevision(4),
        choice: ManaPaymentChoice::Pay(PaymentSelection {
            phyrexian_life: 2,
            floating: vec![0, 0],
            ..Default::default()
        }),
    };
    assert_eq!(
        decode_stored_command(encode_stored_command(&command)).unwrap(),
        command
    );
    let action = SimulationAction {
        player: PlayerId(1),
        kind: SimulationActionKind::Pay(SimulationPaymentSelection {
            phyrexian_life: 2,
            floating: vec![0, 0],
            ..Default::default()
        }),
    };
    assert_eq!(
        decode_recipient_action(&encode_recipient_action(&action)).unwrap(),
        action
    );
}
