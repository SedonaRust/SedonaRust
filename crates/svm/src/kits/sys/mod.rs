//! Natives of the `sys` kit (kitId=0): port of `src/kits/sys/native` with
//! the `std` and `unix` variants, i.e. what the generic unix platform
//! compiles in.

pub mod sys_component;
pub mod sys_file_store_std;
pub mod sys_platform_service_unix;
pub mod sys_std_out_stream_std;
pub mod sys_str;
pub mod sys_sys;
pub mod sys_sys_std;
pub mod sys_sys_unix;
pub mod sys_test;
pub mod sys_type;

use crate::sedona::{NativeMethod, SedonaVm};

/// The state the C natives keep in static storage.
#[derive(Default)]
pub struct SysNatives {
    /// address of sys_Sys_std.c's shared `strbuf` (0 until first used)
    pub(crate) strbuf: u32,
    /// string literals handed to Sedona code: text -> address
    pub(crate) literals: Vec<(&'static str, u32)>,
    /// the open `FILE`s of sys_FileStore_std.c
    pub(crate) files: sys_file_store_std::FileTable,
    /// state of the C library's `rand()`
    pub(crate) rand: sys_sys_std::Rand,
    /// state of sys_Sys_unix.c's `sys_Sys_ticks`
    pub(crate) ticks: sys_sys_unix::Ticks,
}

impl SedonaVm {
    /// The address of a C string literal.  Like a literal in the C code it
    /// has the same address every time and lives as long as the VM.
    pub fn literal(&mut self, s: &'static str) -> u32 {
        if let Some((_, addr)) = self.sys.literals.iter().find(|(lit, _)| *lit == s) {
            return *addr;
        }
        let addr = self.new_cstr(s.as_bytes());
        self.sys.literals.push((s, addr));
        addr
    }
}

/// `NativeMethod kitNatives0[]` of nativetable.c
pub fn kit_natives() -> Vec<Option<NativeMethod>> {
    let natives: [NativeMethod; 62] = [
        sys_sys_unix::sys_sys_platform_type,                            // 0::0
        sys_sys::sys_sys_copy,                                          // 0::1
        sys_sys::sys_sys_malloc,                                        // 0::2
        sys_sys::sys_sys_free,                                          // 0::3
        sys_sys_std::sys_sys_int_str,                                   // 0::4
        sys_sys_std::sys_sys_hex_str,                                   // 0::5
        sys_sys_std::sys_sys_long_str,                                  // 0::6
        sys_sys_std::sys_sys_long_hex_str,                              // 0::7
        sys_sys_std::sys_sys_float_str,                                 // 0::8
        sys_sys_std::sys_sys_double_str,                                // 0::9
        sys_sys::sys_sys_float_to_bits,                                 // 0::10
        sys_sys::sys_sys_double_to_bits,                                // 0::11
        sys_sys::sys_sys_bits_to_float,                                 // 0::12
        sys_sys::sys_sys_bits_to_double,                                // 0::13
        sys_sys_unix::sys_sys_ticks,                                    // 0::14
        sys_sys_unix::sys_sys_sleep,                                    // 0::15
        sys_sys::sys_sys_compare_bytes,                                 // 0::16
        sys_sys::sys_sys_set_bytes,                                     // 0::17
        sys_sys::sys_sys_and_bytes,                                     // 0::18
        sys_sys::sys_sys_or_bytes,                                      // 0::19
        sys_sys::sys_sys_scode_addr,                                    // 0::20
        sys_sys_std::sys_sys_rand,                                      // 0::21
        sys_component::sys_component_invoke_void,                       // 0::22
        sys_component::sys_component_invoke_bool,                       // 0::23
        sys_component::sys_component_invoke_int,                        // 0::24
        sys_component::sys_component_invoke_long,                       // 0::25
        sys_component::sys_component_invoke_float,                      // 0::26
        sys_component::sys_component_invoke_double,                     // 0::27
        sys_component::sys_component_invoke_buf,                        // 0::28
        sys_component::sys_component_get_bool,                          // 0::29
        sys_component::sys_component_get_int,                           // 0::30
        sys_component::sys_component_get_long,                          // 0::31
        sys_component::sys_component_get_float,                         // 0::32
        sys_component::sys_component_get_double,                        // 0::33
        sys_component::sys_component_get_buf,                           // 0::34
        sys_component::sys_component_do_set_bool,                       // 0::35
        sys_component::sys_component_do_set_int,                        // 0::36
        sys_component::sys_component_do_set_long,                       // 0::37
        sys_component::sys_component_do_set_float,                      // 0::38
        sys_component::sys_component_do_set_double,                     // 0::39
        sys_type::sys_type_malloc,                                      // 0::40
        sys_std_out_stream_std::sys_std_out_stream_do_write,            // 0::41
        sys_std_out_stream_std::sys_std_out_stream_do_write_bytes,      // 0::42
        sys_std_out_stream_std::sys_std_out_stream_do_flush,            // 0::43
        sys_file_store_std::sys_file_store_do_size,                     // 0::44
        sys_file_store_std::sys_file_store_do_open,                     // 0::45
        sys_file_store_std::sys_file_store_do_read,                     // 0::46
        sys_file_store_std::sys_file_store_do_read_bytes,               // 0::47
        sys_file_store_std::sys_file_store_do_write,                    // 0::48
        sys_file_store_std::sys_file_store_do_write_bytes,              // 0::49
        sys_file_store_std::sys_file_store_do_tell,                     // 0::50
        sys_file_store_std::sys_file_store_do_seek,                     // 0::51
        sys_file_store_std::sys_file_store_do_flush,                    // 0::52
        sys_file_store_std::sys_file_store_do_close,                    // 0::53
        sys_file_store_std::sys_file_store_rename,                      // 0::54
        sys_test::sys_test_do_main,                                     // 0::55
        sys_str::sys_str_from_bytes,                                    // 0::56
        sys_platform_service_unix::sys_platform_service_do_platform_id, // 0::57
        sys_platform_service_unix::sys_platform_service_get_plat_version, // 0::58
        sys_platform_service_unix::sys_platform_service_get_native_mem_available, // 0::59
        sys_file_store_std::sys_file_store_do_fsync,                    // 0::60
        sys_file_store_std::sys_file_store_remove,                      // 0::61
    ];
    natives.into_iter().map(Some).collect()
}
