use serde::{Deserialize, Serialize};

/// Lifecycle phase of one flow's DNS runtime.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum FlowDnsPhase {
    /// The whole DNS service is stopped.
    Stopped,
    /// The service is running, but this flow has no listener yet.
    Idle,
    /// A listener is being built for this flow.
    Starting,
    /// The flow has a live listener runtime.
    Running,
    /// The last listener build attempt failed.
    Failed,
}

/// Read-only projection of one flow's DNS runtime state, safe to expose over
/// the API. Internal handlers, tokens and dependency sets stay out of it.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct FlowDnsStatus {
    /// Last TCP listener build error for this flow. `null` does **not** mean healthy:
    /// it only means no error is currently recorded. Read `phase` together with it,
    /// and never treat a missing error as success.
    pub tcp_error: Option<String>,
    /// Last DoH listener build error for this flow. `null` has the same meaning as
    /// `tcp_error`: no error recorded, not proof of health.
    pub doh_error: Option<String>,
    pub flow_id: u32,
    pub phase: FlowDnsPhase,
    /// Last failure of any kind for this flow. `null` = nothing recorded; whether the
    /// flow is actually serving is what `phase` says.
    #[cfg_attr(feature = "openapi", schema(required = false, nullable = true))]
    pub last_error: Option<String>,
    pub revision: u64,
    /// Unix timestamp in milliseconds when the snapshot last changed.
    pub updated_at: f64,
}

/// Aggregate health of the DNS service across all tracked flows.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum DnsServicePhase {
    /// The service is not running.
    Stopped,
    /// At least one flow is being started or refreshed.
    Starting,
    /// The service is running but has no tracked flow.
    Idle,
    /// Every tracked flow has a live listener.
    Running,
    /// A flow or an individual transport is unavailable while other listeners are serving.
    Degraded,
    /// No flow is live and at least one flow failed.
    Failed,
}

/// Read-only aggregate DNS service status with per-phase flow counts.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct DnsServiceStatus {
    /// DoH runtime config currently advertised to LAN clients. `null` = DoH is not
    /// being advertised (an ordinary "off", not an error).
    pub advertised_doh: Option<crate::sys_config::DohRuntimeConfig>,
    pub phase: DnsServicePhase,
    pub total_flows: u32,
    pub running_flows: u32,
    pub starting_flows: u32,
    pub idle_flows: u32,
    pub failed_flows: u32,
}
