//! Rust port of the Sedona VM (`svm`): `src/native/vm` of the original plus
//! the native methods of the kits.
//!
//! | original                    | here                         |
//! |-----------------------------|------------------------------|
//! | `sedona.h`                  | [`sedona`]                   |
//! | `scode.h`                   | [`scode`]                    |
//! | `errorcodes.h`              | [`errorcodes`]               |
//! | `vm.c`                      | [`vm`]                       |
//! | `main.c`                    | the `svm` binary (`main.rs`) |
//! | `nativetable.c` (generated) | [`nativetable`]              |
//! | `src/kits/sys/native`       | [`kits::sys`]                |
//! | `src/kits/inet/native`      | [`kits::inet`]               |
//! | `src/kits/serial/native`    | [`kits::serial`]             |
//! | `src/kits/datetimeStd/native` | [`kits::datetime_std`]     |
//!
//! The original only works as a 32-bit program: its stack cells and its
//! reference fields are 32 bits wide and hold native pointers.  This port
//! runs the same scode images (compiled with `refSize="4"`) on any host by
//! giving the VM its own 32-bit address space, see [`memory`].

// first: defines the vprintf! macro the other modules use
#[macro_use]
pub mod sedona;

pub mod errno;
pub mod errorcodes;
pub mod kits;
pub mod memory;
pub mod nativetable;
pub mod printf;
pub mod scode;
pub mod vm;
pub mod x87;

pub use memory::Memory;
pub use nativetable::NativeTable;
pub use sedona::SedonaVm;
