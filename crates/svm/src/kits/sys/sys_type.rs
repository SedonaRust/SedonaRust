//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   22 May 07  Brian Frank  Creation
//
// Port of src/kits/sys/native/sys_Type.c
//

use crate::sedona::*;

// Obj Type.malloc()
pub fn sys_type_malloc(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let self_ = vm.param(params, 0);
    let size = vm.get_type_sizeof(self_);
    let init = vm.get_type_init(self_);

    // allocate memory for instance
    let mem = vm.mem.malloc(size as u32);
    if mem == 0 {
        return NULL_CELL;
    }

    // call instance initializer method
    vm.vm_call(init, &[mem]);

    // return instance pointer
    aval_cell(mem)
}
