use std::collections::VecDeque;

use crate::game::evaluator::{CoreActionEffect, ProgramEffect};
use crate::state::{EvaluationRequest, ScryInstruction};

pub(super) fn evaluated_requests(effects: &[ProgramEffect]) -> Option<VecDeque<EvaluationRequest>> {
    let [
        damage,
        ProgramEffect::CoreAction(CoreActionEffect::ReorderRegionTop {
            player,
            region,
            count,
            destination: Some(destination),
        }),
    ] = effects
    else {
        return None;
    };
    if region != destination {
        return None;
    }
    let damage = super::super::damage::evaluated_request(std::slice::from_ref(damage))?;
    Some(VecDeque::from([
        EvaluationRequest::Damage(damage),
        EvaluationRequest::Scry(ScryInstruction {
            player: *player,
            count: i64::from(*count),
            bottom: None,
        }),
    ]))
}

#[cfg(test)]
pub(in crate::game::resolution_evaluation) mod tests {
    use vizier_core::PlayerId;

    use super::*;
    use crate::state::{ObjectLocation, RegionId, TargetRef};

    pub(in crate::game::resolution_evaluation) fn assert_damage_precedes_scry_in_composed_resolution()
     {
        let library = ObjectLocation {
            region: RegionId::from_index(7),
            container: None,
        };
        let effects = [
            ProgramEffect::Damage {
                target: TargetRef::Player(PlayerId(3)),
                amount: 5,
            },
            ProgramEffect::CoreAction(CoreActionEffect::ReorderRegionTop {
                player: PlayerId(2),
                region: library,
                count: 1,
                destination: Some(library),
            }),
        ];
        let requests = evaluated_requests(&effects).expect("damage then scry requests");
        assert!(matches!(
            requests.front(),
            Some(EvaluationRequest::Damage(_))
        ));
        assert!(matches!(requests.back(), Some(EvaluationRequest::Scry(_))));
        assert_eq!(requests.len(), 2);
    }
}
