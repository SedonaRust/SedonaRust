//! Port of package `sedona.dasp`: the Datagram Authenticated Session Protocol over UDP.
//! Owner: track (a).
//!
//! | Java                              | Rust                                                   |
//! |-----------------------------------|--------------------------------------------------------|
//! | `DaspAcceptor`                    | trait [`dasp_acceptor::DaspAcceptor`]                  |
//! | `DaspConst`                       | constants in [`dasp_const`]                            |
//! | `DaspException`                   | [`dasp_exception::DaspException`] (in [`crate::Error::Dasp`]) |
//! | `DaspMessage`                     | [`dasp_message::DaspMessage`] (a `DaspMsg` + its session) |
//! | `DaspMsg`                         | [`dasp_msg::DaspMsg`]                                  |
//! | `DaspSession`, `DaspSession.Listener` | [`dasp_session::DaspSession`], trait [`dasp_session::DaspSessionListener`] |
//! | `DaspSocket`                      | [`dasp_socket::DaspSocket`]                            |
//! | `DaspSocketInterface` (+ inner `Receiver`, `HouseKeeping` threads) | trait [`dasp_socket_interface::DaspSocketInterface`] + [`dasp_socket_interface::DaspSocketInterfaceBase`] |
//! | `DaspTestHooks`                   | trait [`dasp_test_hooks::DaspTestHooks`] + [`dasp_test_hooks::DaspTestHooksBase`] |
//! | `DefaultDaspSocketInterface`      | [`default_dasp_socket_interface::DefaultDaspSocketInterface`] |
//! | `DiscoveredNode`                  | [`discovered_node::DiscoveredNode`]                    |
//! | `ReceiveQueue` (+ `FullException`) | [`receive_queue::ReceiveQueue`] (crate-private)       |
//! | `ReceiveWindow`                   | [`receive_window::ReceiveWindow`] (crate-private)      |
//! | `SendWindow` (+ `Packet`)         | [`send_window::SendWindow`] (crate-private)            |
//! | `java.net.DatagramPacket`         | [`datagram_packet::DatagramPacket`]                    |
//! | `java.util.Hashtable` options (`dasp.*` strings + the `dasp.test` hooks object) | [`dasp_options::DaspOptions`] |
//!
//! Threads, locks and ownership: see `DESIGN.md` §3.

pub mod dasp_acceptor;
pub mod dasp_const;
pub mod dasp_exception;
pub mod dasp_message;
pub mod dasp_msg;
pub mod dasp_options;
pub mod dasp_session;
pub mod dasp_socket;
pub mod dasp_socket_interface;
pub mod dasp_test_hooks;
pub mod datagram_packet;
pub mod default_dasp_socket_interface;
pub mod discovered_node;
pub(crate) mod receive_queue;
pub(crate) mod receive_window;
pub(crate) mod send_window;

pub use dasp_acceptor::DaspAcceptor;
pub use dasp_exception::DaspException;
pub use dasp_message::DaspMessage;
pub use dasp_msg::DaspMsg;
pub use dasp_options::DaspOptions;
pub use dasp_session::{DaspSession, DaspSessionListener};
pub use dasp_socket::DaspSocket;
pub use dasp_socket_interface::{DaspSocketInterface, DaspSocketInterfaceBase};
pub use dasp_test_hooks::{DaspTestHooks, DaspTestHooksBase, DefaultDaspTestHooks};
pub use datagram_packet::DatagramPacket;
pub use default_dasp_socket_interface::DefaultDaspSocketInterface;
pub use discovered_node::DiscoveredNode;
