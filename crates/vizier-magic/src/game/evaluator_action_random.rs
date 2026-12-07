fn eval_random_target_sacrifice(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Option<Result<(), EvaluationError>> {
    let [target] = inputs else {
        return None;
    };
    Some(target_value(registers, target.index).map(|target| {
        effects.push(ProgramEffect::CoinFlipTargetSacrifice {
            target: target.clone(),
        });
    }))
}
