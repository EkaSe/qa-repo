//! Binary-only command adapters. The library owns run and validation behavior.
pub(crate) mod execution;
pub(crate) mod fix;
pub(crate) mod identity;
pub(crate) mod local;
mod local_lifecycle;
mod transfer;
mod view;
