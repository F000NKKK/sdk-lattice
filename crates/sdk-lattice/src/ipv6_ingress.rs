use ip_lattice::{
    ipv6::Ipv6PacketRef,
    model::Ipv6Address,
    neighbor_discovery::{
        InterfaceUpdates, NeighborLease, ReceiveError, RouteLease, SelectedRoute,
        observe_interface, select_route,
    },
};
use link_lattice::{
    ethernet::{EtherType, EthernetFrameRef, VlanTag},
    model::MacAddress,
};
use std::time::Instant;
use tunnel_lattice::AsyncPacketSource;

/// One received Ethernet packet and any resulting neighbor or route updates.
pub struct Received<P> {
    /// Original provider owner, even if an advertisement was rejected.
    pub frame: P,
    /// Updates or validation error; unrelated traffic reports no changes.
    pub updates: Result<InterfaceUpdates, ReceiveError>,
}

/// Processes IPv6 Neighbor Discovery from one caller-selected Ethernet source.
///
/// One instance belongs to one interface and ordered VLAN stack. MAC/IP
/// authorization must be supplied by the caller, independent of packet
/// validation. The adapter does not send solicitations or change OS tables.
pub struct EthernetIpv6Ingress<'io, R> {
    source: &'io R,
    vlan: &'io [VlanTag],
    routes: &'io mut [RouteLease],
    neighbors: &'io mut [NeighborLease],
}

impl<'io, R> EthernetIpv6Ingress<'io, R> {
    /// Binds an existing Ethernet packet source and its caller-owned state.
    /// Use an empty tag slice for untagged traffic. Tags match by TPID and
    /// VID, not by priority or drop eligibility.
    pub fn new(
        source: &'io R,
        vlan: &'io [VlanTag],
        routes: &'io mut [RouteLease],
        neighbors: &'io mut [NeighborLease],
    ) -> Self {
        Self {
            source,
            vlan,
            routes,
            neighbors,
        }
    }

    /// Accesses the neighbor slots to record pending solicitations or query them.
    pub fn neighbors_mut(&mut self) -> &mut [NeighborLease] {
        self.neighbors
    }

    /// Selects a currently live userspace route learned on this interface.
    pub fn route(
        &self,
        destination: Ipv6Address,
        now: Instant,
        reachable: impl FnMut(Ipv6Address) -> bool,
    ) -> Option<SelectedRoute> {
        select_route(self.routes, destination, now, reachable)
    }

    fn observe_frame(
        &mut self,
        bytes: &[u8],
        authorize: impl FnOnce(MacAddress, Ipv6Address) -> bool,
    ) -> Result<InterfaceUpdates, ReceiveError> {
        let no_update = Ok(InterfaceUpdates::default());
        let Ok(frame) = EthernetFrameRef::parse(bytes) else {
            return no_update;
        };
        let Ok(payload) = frame.encapsulated_bounded(self.vlan.len()) else {
            return no_update;
        };
        if payload.ether_type() != EtherType::IPV6
            || !payload
                .tags()
                .map(vlan_identity)
                .eq(self.vlan.iter().copied().map(vlan_identity))
        {
            return no_update;
        }
        let Ok(packet) = Ipv6PacketRef::parse(payload.payload()) else {
            return no_update;
        };
        // NDP on this ingress profile must immediately follow the IPv6
        // base header. Ordinary traffic does not enter the control plane.
        if packet.next_header() != 58
            || !matches!(packet.payload().first(), Some(134 | 136))
            || !authorize(frame.source(), packet.source())
        {
            return no_update;
        }
        observe_interface(&packet, Instant::now(), true, self.routes, self.neighbors)
    }
}

impl<R: AsyncPacketSource> EthernetIpv6Ingress<'_, R> {
    /// Receives an owner through the Tunnel packet source contract and
    /// applies only authorized advertisements from this virtual link.
    pub async fn recv(
        &mut self,
        authorize: impl FnOnce(MacAddress, Ipv6Address) -> bool,
    ) -> tunnel_lattice::Result<Received<R::Packet>> {
        let frame = self.source.recv_packet().await?;
        let updates = self.observe_frame(frame.as_ref(), authorize);
        Ok(Received { frame, updates })
    }
}

fn vlan_identity(tag: VlanTag) -> (EtherType, u16) {
    (tag.ether_type(), tag.id())
}
