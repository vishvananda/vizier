use crate::compilation::{AbilityCompiler, CompilationError, CompilationStage, lower_and_record};
use std::cell::RefCell;
struct Compiler {
    refuse: Option<CompilationStage>,
    visited: RefCell<Vec<&'static str>>,
    recorded: Vec<u32>,
}
impl AbilityCompiler for Compiler {
    type Input = u16;
    type Prepared = u32;
    type Lowered = Vec<u32>;
    type Verified = u32;
    type Output = usize;
    type Error = &'static str;
    fn prepare(&self, input: u16) -> u32 {
        self.visited.borrow_mut().push("prepare");
        u32::from(input)
    }
    fn lower(&self, prepared: &u32) -> Result<Vec<u32>, &'static str> {
        self.visited.borrow_mut().push("lower");
        if self.refuse == Some(CompilationStage::Lowering) {
            return Err("unsupported syntax");
        }
        Ok(vec![*prepared, 1])
    }
    fn verify(&self, prepared: u32, lowered: Vec<u32>) -> Result<u32, &'static str> {
        self.visited.borrow_mut().push("verify");
        assert_eq!(lowered[0], prepared);
        if self.refuse == Some(CompilationStage::Verification) {
            return Err("invalid operands");
        }
        Ok(lowered.into_iter().sum())
    }
    fn record(&mut self, verified: u32) -> usize {
        self.visited.borrow_mut().push("record");
        self.recorded.push(verified);
        self.recorded.len()
    }
}
#[test]
fn only_verified_abilities_reach_recording_and_failed_attempts_keep_prior_results() {
    let mut compiler = Compiler {
        refuse: None,
        visited: RefCell::new(vec![]),
        recorded: vec![],
    };
    assert_eq!(lower_and_record(&mut compiler, 41), Ok(1));
    assert_eq!(compiler.recorded, [42]);
    assert_eq!(
        *compiler.visited.borrow(),
        ["prepare", "lower", "verify", "record"]
    );
    for (stage, error, visited) in [
        (
            CompilationStage::Lowering,
            "unsupported syntax",
            vec!["prepare", "lower"],
        ),
        (
            CompilationStage::Verification,
            "invalid operands",
            vec!["prepare", "lower", "verify"],
        ),
    ] {
        compiler.refuse = Some(stage);
        compiler.visited.borrow_mut().clear();
        assert_eq!(
            lower_and_record(&mut compiler, 99),
            Err(CompilationError { stage, error })
        );
        assert_eq!(*compiler.visited.borrow(), visited);
        assert_eq!(compiler.recorded, [42]);
    }
    compiler.refuse = None;
    assert_eq!(lower_and_record(&mut compiler, 6), Ok(2));
    assert_eq!(compiler.recorded, [42, 7]);
}

#[test]
fn registered_compilation_retains_origin_only_for_verified_results() {
    use crate::syntax::{SyntaxForm, SyntaxFormRegistry};
    let registry = SyntaxFormRegistry::new(vec![SyntaxForm {
        id: "example.draw",
        mechanic: "example.draw-mechanic",
        recognizer: (),
        fixtures: &["draw-fixtures"],
    }])
    .unwrap();
    let input = || {
        registry
            .recognize(|()| Some(41_u16))
            .unwrap()
            .into_registered()
    };
    let mut compiler = Compiler {
        refuse: None,
        visited: RefCell::new(vec![]),
        recorded: vec![],
    };
    let result = super::compilation::lower_registered_and_record(&mut compiler, input()).unwrap();
    assert_eq!(*result.value(), 1);
    assert_eq!(result.identity(), input().identity());
    assert_eq!(result.identity().fixtures, ["draw-fixtures"]);
    assert_eq!(compiler.recorded, [42]);
    for stage in [CompilationStage::Lowering, CompilationStage::Verification] {
        compiler.refuse = Some(stage);
        let error =
            super::compilation::lower_registered_and_record(&mut compiler, input()).unwrap_err();
        assert_eq!(error.stage, stage);
        assert_eq!(compiler.recorded, [42]);
    }
}
