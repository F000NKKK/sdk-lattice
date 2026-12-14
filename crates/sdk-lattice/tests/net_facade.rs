#![cfg(feature = "net")]

use sdk_lattice::network::net::{
    Ipv4Address, Ipv4Network, Ipv4PrefixLength,
    model::Network,
    mutation::{Mutation, MutationPlan, RouteConfig},
};

#[test]
fn build_route_plan_from_sdk_types_without_opening_a_backend() {
    let destination = Network::from(Ipv4Network::new(
        Ipv4Address::new(192, 0, 2, 0),
        Ipv4PrefixLength::new(24).unwrap(),
    ));
    let route = RouteConfig::new(destination).with_interface_index(1);
    let plan = MutationPlan::from_operations([Mutation::AddRoute(route)]);
    assert!(matches!(plan.operations(), [Mutation::AddRoute(_)]));
    assert_eq!(plan.preflight().prior_state_indices(), &[0]);
}

#[cfg(feature = "net-async")]
#[test]
fn poll_net_events_from_sdk_without_a_runtime_or_os_subscription() {
    use sdk_lattice::network::net::{
        Error,
        backend::AsyncEventReceiver,
        monitoring::{Event, EventFilter},
    };
    use std::{
        pin::Pin,
        task::{Context, Poll, Waker},
    };

    let (sender, mut receiver) = AsyncEventReceiver::bounded();
    let mut cx = Context::from_waker(Waker::noop());
    let mut receiver = Pin::new(&mut receiver);
    assert!(receiver.as_mut().poll_recv(&mut cx).is_pending());
    assert!(sender.send(Event::resync_all(), Event::resync_all));
    assert!(sender.send_error(Error::Unsupported));
    drop(sender);
    let Poll::Ready(Some(Ok(event))) = receiver.as_mut().poll_recv(&mut cx) else {
        panic!("SDK event was not available");
    };
    assert!(EventFilter::none().routes().matches(event));
    assert!(matches!(
        receiver.as_mut().poll_recv(&mut cx),
        Poll::Ready(Some(Err(Error::Unsupported)))
    ));
    assert!(matches!(
        receiver.as_mut().poll_recv(&mut cx),
        Poll::Ready(None)
    ));
}
