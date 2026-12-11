//! Cloud subprocess integration tests against a local `wiremock` server,
//! combined into one test binary (`cargo test -p clickhousectl --test cloud`) to limit link time.

mod support;

mod access;
mod activity;
mod api_keys;
mod auth;
mod backups;
#[cfg(feature = "experimental-claimable")]
mod claim;
mod clickpipes;
mod clickstack;
mod client;
mod context;
#[cfg(feature = "experimental-claimable")]
mod init;
mod organizations;
mod permissions;
mod postgres;
mod query;
mod query_api_endpoints;
mod saved_queries;
mod services;
mod shared;
mod udfs;
