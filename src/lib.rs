#[cfg(test)]
extern crate self as app;

pub mod actions;
#[path = "app.rs"]
mod bootstrap;
mod console;
pub mod http;
pub mod models;
pub mod routes;
#[path = "../database/seeders/mod.rs"]
pub mod seeders;
pub mod support;
pub mod testing;

pub use bootstrap::{configure, create};
