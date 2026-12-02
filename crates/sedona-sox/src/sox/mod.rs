//! Port of package `sedona.sox`: the SOX client (component tree, values, subscriptions,
//! file transfer) over a DASP session.  Owner: track (c), after (a).
//!
//! | Java                    | Rust                                                     |
//! |-------------------------|----------------------------------------------------------|
//! | `FileTransfer`          | [`file_transfer::FileTransfer`]                          |
//! | `ISoxComm`, `ISoxComm.TransferListener` | traits [`isox_comm::ISoxComm`], [`isox_comm::TransferListener`] |
//! | `KitVersion`            | [`kit_version::KitVersion`]                              |
//! | `Main` (+ `Progress`)   | [`main`] (`main(args)`, `usage`, `command`, ...)         |
//! | `Msg`                   | [`msg::Msg`] (derefs to `sedona::Buf`)                    |
//! | `SoxClient`, `SoxClient.Listener` | [`sox_client::SoxClient`] (a cheap clonable handle), trait [`sox_client::SoxClientListener`] |
//! | `SoxComponent`          | [`sox_component::SoxComponent`] (`Arc`, state behind a mutex; the state implements `sedona::Component`) |
//! | `SoxComponentListener`  | trait [`sox_component_listener::SoxComponentListener`]   |
//! | `SoxException`          | [`sox_exception::SoxException`] (in [`crate::Error::Sox`]) |
//! | `SoxExchange`           | [`sox_exchange::SoxExchange`]                            |
//! | `SoxFile` (+ `LocalFile`, `MemoryFile`) | trait [`sox_file::SoxFile`], [`sox_file::LocalFile`], [`sox_file::MemoryFile`] |
//! | `SoxReceiver`           | [`sox_receiver::SoxReceiver`] (crate-private)            |
//! | `SoxUtil`               | [`sox_util::SoxUtil`]                                    |
//! | `VersionInfo`           | [`version_info::VersionInfo`]                            |
//!
//! Threads, locks, the component cache and identity: see `DESIGN.md` §4.

pub mod file_transfer;
pub mod isox_comm;
pub mod kit_version;
pub mod main;
pub mod msg;
pub mod sox_client;
pub mod sox_component;
pub mod sox_component_listener;
pub mod sox_exception;
pub mod sox_exchange;
pub mod sox_file;
pub(crate) mod sox_receiver;
pub mod sox_util;
pub mod version_info;

pub use file_transfer::FileTransfer;
pub use isox_comm::{ISoxComm, TransferListener};
pub use kit_version::KitVersion;
pub use msg::Msg;
pub use sox_client::{SoxClient, SoxClientListener};
pub use sox_component::{SoxComponent, SoxComponentState};
pub use sox_component_listener::SoxComponentListener;
pub use sox_exception::SoxException;
pub use sox_exchange::SoxExchange;
pub use sox_file::{SharedBuf, SoxFile};
pub use sox_util::SoxUtil;
pub use version_info::VersionInfo;

/// `try { f(); } catch (Throwable e) { e.printStackTrace(); }` around a user callback
/// (listener): a panic is caught and printed as `java.lang.RuntimeException: <message>` on
/// stderr (Rust's panic hook prints its own line first; the original's stack frames are not
/// reproduced).  Returns whether `f` completed.
pub(crate) fn catch_throwable<F: FnOnce()>(f: F) -> bool {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(()) => true,
        Err(p) => {
            let msg = p
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            jeprintln!("java.lang.RuntimeException: {}", msg);
            false
        }
    }
}

#[cfg(test)]
mod tests;
