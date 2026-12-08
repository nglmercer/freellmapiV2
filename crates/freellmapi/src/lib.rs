//! Public embedding surface for FreeLLMAPI.
//!
//! Use [`ServerBuilder`] to run the OpenAI-compatible proxy inside a Rust
//! application, or use [`models`] for provider/model discovery only. Advanced
//! internals remain available under [`server`], but the root exports are the
//! intended stable embedding API.
//!
//! The current implementation keeps database, authentication, provider and
//! runtime state process-wide. Embedders should therefore start one server
//! configuration per process; sequential restart is possible after shutdown.

pub use ::getmodelsapi as models;
pub use ::server;

pub use server::config::{
    Config, DashboardConfig, DatabaseConfig, LimitsConfig, LoggingConfig, MediaConfig,
    MetadataConfig, ServerConfig, SourcesConfig,
};
pub use server::runtime::{ServerBuilder, ServerError, ServerHandle};

/// Common imports for embedded applications.
pub mod prelude {
    pub use crate::{Config, ServerBuilder, ServerError, ServerHandle};
}
