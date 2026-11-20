//! Deterministic CPU lattice, pose placement, recording and timeline for spacebodyflow.

pub mod lattice;
pub mod pose;
pub mod settings;
pub mod take;
pub use take::{Engine, Take, Timeline};
