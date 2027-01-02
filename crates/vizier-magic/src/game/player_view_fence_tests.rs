use vizier_core::{MatchId, PlayerId};

use crate::game::test_support::{
    Driver, engine_with_cardpack_and_opening, object_in, play_land, supported_playtest_pack,
};
use crate::state::ZoneKind;
use crate::{MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, Target};

const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const P1: PlayerId = PlayerId(1);

fn restore(engine: &MagicEngine) -> MagicEngine {
    MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
        .expect("restored engine")
}

#[test]
fn the_open_choice_digest_follows_each_answer_and_survives_a_restore() {
    let deck = [[MOUNTAIN; 8].as_slice(), &[BOLT]].concat();
    let mut engine = engine_with_cardpack_and_opening(
        MatchId(*b"open-choice-hash"),
        supported_playtest_pack(),
        &deck,
        &deck,
        7,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    play_land(&mut engine, &mut driver, P1, MOUNTAIN);
    assert_eq!(engine.open_choice_digest(), None);

    let bolt = object_in(&engine, Some(P1), ZoneKind::Hand, BOLT);
    let cast = MagicCommand::CastSpell { object: bolt };
    let MagicOutcome::Suspended(targets) = driver.submit(&mut engine, P1, cast, "cast".to_owned())
    else {
        panic!("target choice");
    };
    let revision = engine.state().revision;
    let choosing = engine.open_choice_digest().expect("target choice");
    assert_eq!(restore(&engine).open_choice_digest(), Some(choosing));

    let target = targets
        .choose_single(Target::Player(PlayerId(2)))
        .expect("legal target");
    let MagicOutcome::SuspendedPayment(payment) =
        driver.submit(&mut engine, P1, target, "target".to_owned())
    else {
        panic!("payment");
    };
    assert_eq!(engine.state().revision, revision, "nothing is committed");
    let paying = engine.open_choice_digest().expect("payment");
    assert_ne!(paying, choosing);
    assert_eq!(restore(&engine).open_choice_digest(), Some(paying));

    let pay = MagicCommand::ChoosePayment {
        decision_id: payment.id,
        decision_revision: payment.expected_revision,
        choice: ManaPaymentChoice::auto_pay(),
    };
    driver.commit(&mut engine, P1, pay);
    assert_eq!(engine.open_choice_digest(), None);
}
