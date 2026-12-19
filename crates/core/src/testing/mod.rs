//! Dublês das portas e o contrato que todo adaptador de `Store` deve cumprir.

mod fakes;
mod mem_store;
pub mod repos_contract;
mod store_contract;

pub use fakes::{FakeHost, FakeStructurer, FixedClock};
pub use mem_store::MemStore;
pub use store_contract::store_contract;
