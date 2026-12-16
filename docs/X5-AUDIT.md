# Desktop diagnostic audit

The desktop interface in `x5-ui/` exposes named diagnostic operations through Tauri. The Rust backend and K+DCAN transport check requests and require matching controller identities for manufacturer-specific operations. The simulator uses synthetic responses.

Supported coding and service procedures require explicit review. See the [capability guide](X5-SERVICE-CAPABILITIES.md), [module profiles](X5-MODULE-PROFILES.md), and [validation notes](X5-VALIDATION.md).
