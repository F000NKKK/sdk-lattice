//! Domain-tagged capability queries, without changing provider identities.
//!
//! Only the selected provider is queried. Different provider scopes cannot
//! accidentally satisfy each other's flags. No provider is created implicitly.

#[cfg(feature = "memory")]
pub use mem_materia::platform::{
    Capability as MemoryCapability, CapabilityProvider as MemoryCapabilityProvider,
};

#[cfg(feature = "runtime")]
pub use async_lattice::platform::{
    Capability as AsyncCapability, CapabilityProvider as AsyncCapabilityProvider,
};

#[cfg(feature = "net")]
pub use net_lattice::{Capability as NetCapability, CapabilityProvider as NetCapabilityProvider};

#[cfg(feature = "tunnel")]
pub use tunnel_lattice::{
    Capability as TunnelCapability, CapabilityProvider as TunnelCapabilityProvider,
};

/// The provider scope of a capability request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Domain {
    /// Memory provider scope.
    Memory,
    /// Async provider scope.
    Async,
    /// Net provider scope.
    Net,
    /// Tunnel provider scope.
    Tunnel,
}

/// A request or report using the original domain-specific flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Capability {
    /// Memory capabilities.
    #[cfg(feature = "memory")]
    Memory(MemoryCapability),
    /// Async capabilities.
    #[cfg(feature = "runtime")]
    Async(AsyncCapability),
    /// Net capabilities.
    #[cfg(feature = "net")]
    Net(NetCapability),
    /// Tunnel capabilities.
    #[cfg(feature = "tunnel")]
    Tunnel(TunnelCapability),
}

/// Unified read-only capability interface.
pub trait CapabilityProvider {
    /// Queries one attached domain, or returns None if absent.
    fn capabilities(&self, domain: Domain) -> Option<Capability>;

    /// Tests all flags in the requested domain. An absent provider is false.
    fn supports(&self, required: Capability) -> bool;

    /// Tests every request, stopping at the first unsupported capability.
    fn supports_all(&self, required: &[Capability]) -> bool {
        required
            .iter()
            .copied()
            .all(|capability| self.supports(capability))
    }
}

/// An allocation-free collection of borrowed, explicitly supplied providers.
///
/// Multiple devices in one domain should use separate instances; flags are
/// never unioned across different devices or privilege scopes.
#[derive(Default)]
pub struct Providers<'a> {
    _lifetime: core::marker::PhantomData<&'a ()>,
    #[cfg(feature = "memory")]
    memory: Option<&'a dyn MemoryCapabilityProvider<Set = MemoryCapability>>,
    #[cfg(feature = "runtime")]
    runtime: Option<&'a dyn AsyncCapabilityProvider<Set = AsyncCapability>>,
    #[cfg(feature = "net")]
    net: Option<&'a dyn NetCapabilityProvider<Set = NetCapability>>,
    #[cfg(feature = "tunnel")]
    tunnel: Option<&'a dyn TunnelCapabilityProvider<Set = TunnelCapability>>,
}

impl<'a> Providers<'a> {
    /// Creates an empty provider set. Nothing is detected or opened.
    pub fn new() -> Self {
        Self::default()
    }

    /// Attaches one borrowed Memory provider, replacing any previous one.
    #[cfg(feature = "memory")]
    pub fn with_memory(mut self, provider: &'a dyn MemoryCapabilityProvider<Set = MemoryCapability>) -> Self {
        self.memory = Some(provider);
        self
    }

    /// Attaches one borrowed Async provider, replacing any previous one.
    #[cfg(feature = "runtime")]
    pub fn with_async(mut self, provider: &'a dyn AsyncCapabilityProvider<Set = AsyncCapability>) -> Self {
        self.runtime = Some(provider);
        self
    }

    /// Attaches one borrowed Net provider, replacing any previous one.
    #[cfg(feature = "net")]
    pub fn with_net(mut self, provider: &'a dyn NetCapabilityProvider<Set = NetCapability>) -> Self {
        self.net = Some(provider);
        self
    }

    /// Attaches one borrowed Tunnel provider, replacing any previous one.
    #[cfg(feature = "tunnel")]
    pub fn with_tunnel(mut self, provider: &'a dyn TunnelCapabilityProvider<Set = TunnelCapability>) -> Self {
        self.tunnel = Some(provider);
        self
    }
}

impl CapabilityProvider for Providers<'_> {
    fn capabilities(&self, domain: Domain) -> Option<Capability> {
        match domain {
            #[cfg(feature = "memory")]
            Domain::Memory => self
                .memory
                .map(|provider| Capability::Memory(provider.capabilities())),
            #[cfg(feature = "runtime")]
            Domain::Async => self
                .runtime
                .map(|provider| Capability::Async(provider.capabilities())),
            #[cfg(feature = "net")]
            Domain::Net => self
                .net
                .map(|provider| Capability::Net(provider.capabilities())),
            #[cfg(feature = "tunnel")]
            Domain::Tunnel => self
                .tunnel
                .map(|provider| Capability::Tunnel(provider.capabilities())),
            #[cfg(not(all(
                feature = "memory",
                feature = "runtime",
                feature = "net",
                feature = "tunnel"
            )))]
            _ => None,
        }
    }

    fn supports(&self, required: Capability) -> bool {
        match required {
            #[cfg(feature = "memory")]
            Capability::Memory(flags) => self
                .memory
                .is_some_and(|provider| provider.supports(flags)),
            #[cfg(feature = "runtime")]
            Capability::Async(flags) => self
                .runtime
                .is_some_and(|provider| provider.supports(flags)),
            #[cfg(feature = "net")]
            Capability::Net(flags) => self
                .net
                .is_some_and(|provider| provider.supports(flags)),
            #[cfg(feature = "tunnel")]
            Capability::Tunnel(flags) => self
                .tunnel
                .is_some_and(|provider| provider.supports(flags)),
        }
    }
}

/// Adapts a borrowed facade query or another callable to a domain provider.
///
/// The callable is evaluated on demand and is never executed at construction.
#[cfg(any(
    feature = "memory",
    feature = "runtime",
    feature = "net",
    feature = "tunnel"
))]
pub struct Query<F, S>(F, core::marker::PhantomData<fn() -> S>);

#[cfg(any(
    feature = "memory",
    feature = "runtime",
    feature = "net",
    feature = "tunnel"
))]
impl<F, S> Query<F, S>
where
    F: Fn() -> S,
{
    /// Wraps a query without allocation or invoking it.
    pub fn new(query: F) -> Self {
        Self(query, core::marker::PhantomData)
    }
}

#[cfg(feature = "memory")]
impl<F: Fn() -> MemoryCapability> MemoryCapabilityProvider for Query<F, MemoryCapability> {
    type Set = MemoryCapability;
    fn capabilities(&self) -> MemoryCapability {
        (self.0)()
    }
}

#[cfg(feature = "runtime")]
impl<F: Fn() -> AsyncCapability> AsyncCapabilityProvider for Query<F, AsyncCapability> {
    type Set = AsyncCapability;
    fn capabilities(&self) -> AsyncCapability {
        (self.0)()
    }
}

#[cfg(feature = "net")]
impl<F: Fn() -> NetCapability> NetCapabilityProvider for Query<F, NetCapability> {
    type Set = NetCapability;
    fn capabilities(&self) -> NetCapability {
        (self.0)()
    }
}

#[cfg(feature = "tunnel")]
impl<F: Fn() -> TunnelCapability> TunnelCapabilityProvider for Query<F, TunnelCapability> {
    type Set = TunnelCapability;
    fn capabilities(&self) -> TunnelCapability {
        (self.0)()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_requirement_set_is_satisfied_without_queries() {
        assert!(Providers::new().supports_all(&[]));
    }

    #[test]
    fn empty_provider_has_no_domain_report() {
        let providers = Providers::new();
        for domain in [Domain::Memory, Domain::Async, Domain::Net, Domain::Tunnel] {
            assert_eq!(providers.capabilities(domain), None);
        }
    }

    #[cfg(all(
        feature = "memory",
        feature = "runtime",
        feature = "net",
        feature = "tunnel"
    ))]
    #[test]
    fn routes_only_requested_domain_and_preserves_original_flags() {
        use core::cell::Cell;

        let counts = [Cell::new(0), Cell::new(0), Cell::new(0), Cell::new(0)];
        let memory = Query::new(|| {
            counts[0].set(counts[0].get() + 1);
            MemoryCapability::AVX2
        });
        let runtime = Query::new(|| {
            counts[1].set(counts[1].get() + 1);
            AsyncCapability::BMI2
        });
        let net = Query::new(|| {
            counts[2].set(counts[2].get() + 1);
            NetCapability::IPV6
        });
        let tunnel = Query::new(|| {
            counts[3].set(counts[3].get() + 1);
            TunnelCapability::DEVICE_MUTATION
        });
        let providers = Providers::new()
            .with_memory(&memory)
            .with_async(&runtime)
            .with_net(&net)
            .with_tunnel(&tunnel);
        assert_eq!(counts.each_ref().map(Cell::get), [0; 4]);
        assert!(providers.supports(Capability::Memory(MemoryCapability::AVX2)));
        assert_eq!(counts.each_ref().map(Cell::get), [1, 0, 0, 0]);
        assert!(providers.supports(Capability::Async(AsyncCapability::BMI2)));
        assert!(!providers.supports(Capability::Async(AsyncCapability::EPOLL)));
        assert!(providers.supports(Capability::Net(NetCapability::IPV6)));
        assert!(providers.supports(Capability::Tunnel(TunnelCapability::DEVICE_MUTATION)));
        assert_eq!(counts.each_ref().map(Cell::get), [1, 2, 1, 1]);
        assert_eq!(
            providers.capabilities(Domain::Net),
            Some(Capability::Net(NetCapability::IPV6))
        );
        assert_eq!(counts.each_ref().map(Cell::get), [1, 2, 2, 1]);
        assert!(!Providers::new().supports(Capability::Memory(MemoryCapability::NONE)));
        assert!(!Providers::new().supports(Capability::Net(NetCapability::empty())));
        let before = counts.each_ref().map(Cell::get);
        assert!(!providers.supports_all(&[
            Capability::Memory(MemoryCapability::BMI2),
            Capability::Net(NetCapability::IPV6),
        ]));
        assert_eq!(
            counts.each_ref().map(Cell::get),
            [before[0] + 1, before[1], before[2], before[3]]
        );
    }

    #[cfg(all(
        feature = "memory-runtime-dispatch",
        feature = "native-async",
        any(target_os = "linux", target_os = "macos", target_os = "windows")
    ))]
    #[test]
    fn native_providers_compose_without_duplicate_detection() {
        let memory = mem_materia::native::hardware::NativeCapabilities;
        let runtime = async_lattice::native::capability::NativeCapabilities;
        let providers = Providers::new().with_memory(&memory).with_async(&runtime);
        assert_eq!(
            providers.supports(Capability::Memory(MemoryCapability::BMI2)),
            providers.supports(Capability::Async(AsyncCapability::BMI2))
        );
    }
}
