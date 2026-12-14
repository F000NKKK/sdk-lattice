#![cfg(feature = "flow")]

use sdk_lattice::policy::flow::{
    Action, CompileOptions, DomainMatch, Flow, PolicyPlan, PolicyStore, PublishError, Rule,
};
use std::sync::Barrier;

fn plan(action: Action) -> PolicyPlan {
    PolicyPlan::compile(
        vec![Rule {
            destination: None,
            domain: Some(DomainMatch::Suffix("example.test".into())),
            application: None,
            action,
        }],
        Action::Direct,
        CompileOptions::default(),
    )
}

#[test]
fn replacing_a_flow_policy_keeps_in_flight_decisions_and_rejects_stale_updates() {
    let store = PolicyStore::new(plan(Action::Route("original".into())));
    let original = store.snapshot();
    let input = Flow {
        domain: Some("CDN.example.test."),
        ..Flow::default()
    };
    let other = Flow {
        domain: Some("notexample.test"),
        ..Flow::default()
    };
    let generation = original.generation();
    let start = Barrier::new(2);
    let decide = |action| {
        let next = plan(action);
        start.wait();
        store.publish(generation, next)
    };
    let (a, b) = std::thread::scope(|scope| {
        let handle = scope.spawn(|| decide(Action::Block));
        let b = decide(Action::Route("updated".into()));
        (handle.join().unwrap(), b)
    });
    let current = store.snapshot();
    let (winner, loser, expected) = match (a, b) {
        (Ok(winner), Err(loser)) => (winner, loser, Action::Block),
        (Err(loser), Ok(winner)) => (winner, loser, Action::Route("updated".into())),
        _ => panic!("exactly one policy publication must win"),
    };
    assert_eq!(current.generation(), generation + 1);
    assert_eq!(winner.generation(), current.generation());
    assert_eq!(
        loser,
        PublishError::Stale {
            expected: generation,
            actual: current.generation()
        }
    );
    assert_eq!(current.plan().policy().evaluate(&input).action, &expected);
    assert_eq!(
        original.plan().policy().evaluate(&input).action,
        &Action::Route("original".into())
    );
    assert_eq!(
        original.plan().policy().evaluate(&other).action,
        &Action::Direct
    );
}
