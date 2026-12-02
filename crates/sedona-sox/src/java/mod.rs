//! JDK stand-ins the client code needs and `sedona::util` does not have.
//!
//! | JDK                                    | Rust                         | owner |
//! |----------------------------------------|------------------------------|-------|
//! | `java.util.Random` (`nextInt()`)       | [`random::JavaRandom`]       | (a) dasp |
//! | `InetAddress.toString()`, `getByName`  | [`inet`]                     | (a) dasp |
//! | `java.util.Properties` iteration order and `toString()` | [`properties::JavaProperties`] | (c) sox |
//! | a reentrant object monitor (`synchronized` methods that call each other) | [`monitor::ReentrantMonitor`] | (c) sox |
//! | `System.out` / `System.err` `println` that never panic on a closed pipe | [`system`] (`jprintln!`, `jeprintln!`) | all |
//!
//! See `DESIGN.md` §2 for why each exists.

pub mod properties;
pub mod inet;
pub mod monitor;
pub mod random;
pub(crate) mod system;

pub use properties::JavaProperties;
pub use monitor::ReentrantMonitor;
pub use random::JavaRandom;
