//! Fakes of the ports and the contract every `Store` adapter must fulfil.

mod fakes;
mod mem_store;
pub mod repos_contract;
mod store_contract;

pub use fakes::{FakeHost, FakeStructurer, FixedClock};
pub use mem_store::MemStore;
pub use store_contract::store_contract;
