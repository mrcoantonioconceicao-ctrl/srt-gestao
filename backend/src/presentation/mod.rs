mod assistant;
mod auth;
mod compliance;
mod dto;
mod health;
mod management;
mod medications;
mod resident_chart;
mod routes;

pub(crate) use routes::{AppState, router};
