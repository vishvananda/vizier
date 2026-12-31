use vizier_core::{ActorId, ClientCommandId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PriorityState, ZoneKind};
use vizier_magic_wire::{
    CardPack, CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
};

#[path = "recipient_roundtrip.rs"]
mod recipient_roundtrip;
pub(crate) use recipient_roundtrip::{
    PublicWait, view_roundtrip_and_root, view_roundtrip_public_wait,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);

pub(crate) fn submit(
    engine: &mut MagicEngine,
    id: &mut u64,
    player: PlayerId,
    command: MagicCommand,
) -> MagicOutcome {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(*id),
        actor: ActorId(100 + u64::from(player.0)),
        player,
        base_revision: engine.state().revision(),
        origin: CommandOrigin::Player,
    };
    let result = engine.submit(meta, command);
    if matches!(result, MagicOutcome::Committed(_)) {
        *id += 1;
    }
    result
}

#[path = "issued_action.rs"]
mod issued_action;
pub(crate) use issued_action::issued;

pub(crate) fn pass(engine: &mut MagicEngine, id: &mut u64) -> MagicOutcome {
    let PriorityState::Window { holder, .. } = engine
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .priority
    else {
        panic!("priority")
    };
    submit(engine, id, holder, MagicCommand::PassPriority)
}

/// Allow a quiet turn to advance through the declaration of no attackers.
pub(crate) fn advance_quietly(game: &mut MagicEngine, id: &mut u64) -> MagicOutcome {
    let context = game.state().active_flow_context().unwrap();
    let flow = context.flow();
    if matches!(flow.priority, PriorityState::Window { .. }) {
        return pass(game, id);
    }
    assert_eq!(
        flow.turn.step,
        Some(vizier_magic_wire::state::StepKind::DeclareAttackers)
    );
    let actor = flow.turn.normal_turn_player;
    submit(
        game,
        id,
        actor,
        MagicCommand::DeclareAttackers {
            attacker_defenders: vec![],
            attackers: vec![],
            defender: if actor == A { B } else { A },
            bands: vec![],
        },
    )
}

pub(crate) fn region(engine: &MagicEngine, player: PlayerId, kind: ZoneKind) -> Vec<ObjectId> {
    let context = engine.state().active_flow_context().unwrap();
    context
        .objects_in(context.location(kind, Some(player)).unwrap())
        .unwrap()
        .to_vec()
}

pub(crate) fn wire_pack(source: &str) -> CardPack {
    use vizier_content_magic_compiler::OracleGrammarCompiler;
    let compiler = OracleGrammarCompiler::shared().expect("fixture Oracle Grammar");
    let ruleset = vizier_content_magic_compiler::default_ruleset().expect("fixture ruleset");
    let cards = source
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            compiler
                .compile_json_line(line, &ruleset)
                .expect("fixture Oracle source")
        })
        .collect::<Vec<_>>();
    let evidence = vizier_content_magic_compiler::draft_evidence(&cards).expect("fixture evidence");
    let artifact = compiler
        .compile_cardpack_artifact(source, &evidence)
        .expect("fixture cardpack");
    CardPack::from_artifact(&artifact).expect("admitted fixture cardpack")
}

pub(crate) fn finish_payment(engine: &mut MagicEngine, id: &mut u64, outcome: MagicOutcome) {
    match outcome {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            *id = engine
                .pending_command_id()
                .expect("pending payment command")
                .0;
            let outcome = submit(
                engine,
                id,
                payment.player,
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: vizier_magic_wire::ManaPaymentChoice::auto_pay(),
                },
            );
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "payment: {outcome:?}"
            );
        }
        other => panic!("expected committed action or payment: {other:?}"),
    }
}

#[path = "issued_payment.rs"]
mod issued_payment;
pub(crate) use issued_payment::{issued_payment, issued_payment_with_picks};
