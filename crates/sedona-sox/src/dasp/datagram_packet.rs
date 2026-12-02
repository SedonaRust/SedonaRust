//! `java.net.DatagramPacket`: the unit a [`DaspSocketInterface`] sends and receives.
//! Owner: track (a).
//!
//! [`DaspSocketInterface`]: super::DaspSocketInterface

use std::net::IpAddr;

/// A datagram buffer plus the remote endpoint.  `data[..length]` is the content; like the
/// Java packet, `receive` sets `length` to the number of bytes received and the address and
/// port to the sender.
#[derive(Debug, Clone)]
pub struct DatagramPacket {
    /// `getData()`
    pub data: Vec<u8>,
    /// `getLength()`
    pub length: usize,
    /// `getAddress()`; `None` until set.
    pub address: Option<IpAddr>,
    /// `getPort()`; `-1` until set.
    pub port: i32,
}

impl DatagramPacket {
    /// `new DatagramPacket(new byte[size], size)`
    pub fn new(size: usize) -> DatagramPacket {
        DatagramPacket { data: vec![0u8; size], length: size, address: None, port: -1 }
    }

    /// `new DatagramPacket(buf, length, address, port)`
    pub fn to(data: Vec<u8>, length: usize, address: IpAddr, port: i32) -> DatagramPacket {
        let length = length.min(data.len());
        DatagramPacket { data, length, address: Some(address), port }
    }

    /// `data[..length]`
    pub fn as_slice(&self) -> &[u8] {
        &self.data[..self.length.min(self.data.len())]
    }
}
