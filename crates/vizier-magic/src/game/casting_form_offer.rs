//! An alternative casting form offer must have payment and legal targets in the same casting
//! form. Preview the ordinary locked-choice owner for each form.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    CommandOrigin, MagicCommandMeta, MagicEngine,
    in_flight::{InFlightAction, InFlightSubject},
};
use crate::state::{ModeId, StackChoices};
use vizier_core::{ActorId, ClientCommandId, PlayerId};

pub(super) fn can_offer(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    prohibited: &[vizier_content_magic::ExpansionCode],
) -> bool {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(0),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    };
    [ModeId(1), ModeId(2)].into_iter().any(|mode| {
        // A casting branch is no alternative cost, so any way to cast allows it.
        if mode == ModeId(2)
            && super::casting_form::cost_id(engine, subject).is_some()
            && !super::casting_form::available(engine, subject)
        {
            return false;
        }
        let mut choices = StackChoices {
            modes: vec![mode],
            ..StackChoices::default()
        };
        super::casting_branch::record_choice(engine, subject, &mut choices);
        if !super::actions::target_groups_have_completion(
            &engine.legal_target_groups_for_subject_with_choices(subject, &choices),
        ) {
            return false;
        }
        let Ok(mut cursor) = InFlightAction::for_subject_modes(
            &engine.state,
            meta,
            subject,
            1,
            1,
            vec![ModeId(1), ModeId(2)],
        ) else {
            return false;
        };
        if cursor.begin_payment(choices).is_err() {
            return false;
        }
        let mut preview = engine.clone();
        preview.in_flight = Some(cursor);
        preview.can_offer_cast_subject_with(
            player,
            subject.object(),
            prohibited,
            matches!(subject, InFlightSubject::CastBack(_)),
        )
    })
}
