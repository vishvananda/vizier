//! A Spree offer needs a payable mode with legal targets in that same selection.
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
    let Some(choice) = engine
        .ability_for_subject(subject)
        .and_then(|ability| ability.mode_choice.as_ref())
    else {
        return false;
    };
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(0),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    };
    // Costs are nonnegative and min=1, so any payable subset has a payable
    // singleton. Targets from unselected modes do not constrain that singleton.
    choice.modes.iter().any(|mode| {
        let choices = StackChoices {
            modes: vec![ModeId(mode.ordinal)],
            ..StackChoices::default()
        };
        if !super::actions::target_groups_have_completion(
            &engine.legal_target_groups_for_subject_with_choices(subject, &choices),
        ) {
            return false;
        }
        let Ok(mut cursor) = InFlightAction::for_subject_modes(
            &engine.state,
            meta,
            subject,
            u32::from(choice.minimum),
            u32::from(choice.maximum),
            choice
                .modes
                .iter()
                .map(|mode| ModeId(mode.ordinal))
                .collect(),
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
