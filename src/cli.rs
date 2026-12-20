//! Binary-only command adapters. The library owns run and validation behavior.
pub(crate) mod fix;
pub(crate) mod identity;
pub(crate) mod local;
mod local_lifecycle;
#[cfg(feature = "shared-service")]
pub(crate) mod service_client;
mod transfer;
mod view;

#[cfg(feature = "shared-service")]
pub(crate) mod admin;
