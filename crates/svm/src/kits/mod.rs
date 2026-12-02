//! Native methods of the kits (`src/kits/<kit>/native` in the original),
//! one module per kit: those of the `tridium-generic-unix` platform
//! (platforms/src/generic/unix/generic-unix.xml).  Its fifth native kit,
//! platUnix, has no native methods; what `platUnix::UnixPlatformService`
//! needs are the `sys::PlatformService` natives in [`sys`].

pub mod datetime_std;
pub mod inet;
pub mod serial;
pub mod sys;
