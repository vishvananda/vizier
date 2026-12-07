use crate::catalog_compilation::{CatalogCompiler, Error, Stage, build_admit_and_record};
use std::{cell::RefCell, rc::Rc};

struct Policy {
    stop: Option<Stage>,
    visited: Rc<RefCell<Vec<Stage>>>,
}
struct Draft(Policy, Vec<u32>);
struct Admitted(Draft);
impl CatalogCompiler for Policy {
    type Input = Vec<u32>;
    type Draft = Draft;
    type Admitted = Admitted;
    type Output = Vec<u32>;
    type Error = &'static str;

    fn build(self, input: Self::Input) -> Result<Draft, Self::Error> {
        self.visit(Stage::Build)?;
        Ok(Draft(self, input))
    }
    fn admit(draft: Draft) -> Result<Admitted, Self::Error> {
        draft.0.visit(Stage::Admission)?;
        Ok(Admitted(draft))
    }
    fn record(Admitted(Draft(policy, definitions)): Admitted) -> Result<Self::Output, Self::Error> {
        policy.visit(Stage::Record)?;
        Ok(definitions)
    }
}
impl Policy {
    fn visit(&self, stage: Stage) -> Result<(), &'static str> {
        self.visited.borrow_mut().push(stage);
        if self.stop == Some(stage) {
            Err("refused graph")
        } else {
            Ok(())
        }
    }
}

#[test]
fn catalog_failures_stop_later_hooks_and_never_return_partial_definitions() {
    let stages = [Stage::Build, Stage::Admission, Stage::Record];
    for (index, stage) in stages.into_iter().enumerate() {
        let visited = Rc::new(RefCell::new(Vec::new()));
        let policy = Policy {
            stop: Some(stage),
            visited: visited.clone(),
        };
        assert_eq!(
            build_admit_and_record(policy, vec![9, 2]),
            Err(Error {
                stage,
                error: "refused graph",
            })
        );
        assert_eq!(*visited.borrow(), stages[..=index]);
    }
    let visited = Rc::new(RefCell::new(Vec::new()));
    let policy = Policy {
        stop: None,
        visited: visited.clone(),
    };
    assert_eq!(build_admit_and_record(policy, vec![9, 2]), Ok(vec![9, 2]));
    assert_eq!(*visited.borrow(), stages);
}
