//
// Copyright (c) 2007 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//
// History:
//   26 Apr 07  Brian Frank  Creation
//
// Port of src/kits/sys/native/sys_Component.c
//

use crate::memory::block2addr;
use crate::sedona::*;
use crate::x87;

//////////////////////////////////////////////////////////////////////////
// Error Handling
//////////////////////////////////////////////////////////////////////////

fn access_error(vm: &mut SedonaVm, method: &str, comp: u32, slot: u32) -> NativeResult {
    let typ = vm.get_comp_type(comp);
    let kit = vm.get_type_kit(typ);
    let kit_name = vm.get_kit_name(kit);
    let type_name = vm.get_type_name(typ);
    let slot_name = vm.get_slot_name(slot);

    // printf("ERROR: %s::%s.%s %s\n", kitName, typeName, slotName, method);
    let mut msg = b"ERROR: ".to_vec();
    msg.extend_from_slice(vm.mem.cstr(kit_name));
    msg.extend_from_slice(b"::");
    msg.extend_from_slice(vm.mem.cstr(type_name));
    msg.push(b'.');
    msg.extend_from_slice(vm.mem.cstr(slot_name));
    msg.push(b' ');
    msg.extend_from_slice(method.as_bytes());
    msg.push(b'\n');
    vm.print(&msg);

    ZERO_CELL
}

/// The locals every native here starts with: self, slot, the type id of
/// the slot's type and the slot handle (the field offset of a property,
/// the vtable index of an action).
fn slot_info(vm: &mut SedonaVm, params: usize) -> (u32, u32, u8, u16) {
    let self_ = vm.param(params, 0);
    let slot = vm.param(params, 1);
    let slot_type = vm.get_slot_type(slot);
    let type_id = vm.get_type_id(slot_type);
    let offset = vm.get_slot_handle(slot);
    (self_, slot, type_id, offset)
}

//////////////////////////////////////////////////////////////////////////
// Getters
//////////////////////////////////////////////////////////////////////////

// bool Component.getBool(Slot)
pub fn sys_component_get_bool(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let (self_, slot, type_id, offset) = slot_info(vm, params);

    if type_id != BOOL_TYPE_ID {
        return access_error(vm, "getBool", self_, slot);
    }

    vm.get_byte(self_, offset as i32) as NativeResult
}

// int Component.getInt(Slot)
pub fn sys_component_get_int(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let (self_, slot, type_id, offset) = slot_info(vm, params);

    match type_id {
        BYTE_TYPE_ID => vm.get_byte(self_, offset as i32) as NativeResult,
        SHORT_TYPE_ID => vm.get_short(self_, offset as i32) as NativeResult,
        INT_TYPE_ID => ival_cell(vm.get_int(self_, offset as i32)),
        _ => access_error(vm, "getInt", self_, slot),
    }
}

// long Component.getLong(Slot)
pub fn sys_component_get_long(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let (self_, slot, type_id, offset) = slot_info(vm, params);

    if type_id != LONG_TYPE_ID {
        access_error(vm, "getLong", self_, slot);
        return 0;
    }

    vm.get_wide(self_, offset as i32)
}

// int Component.getFloat(Slot)
pub fn sys_component_get_float(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let (self_, slot, type_id, offset) = slot_info(vm, params);

    if type_id != FLOAT_TYPE_ID {
        return access_error(vm, "getFloat", self_, slot);
    }

    // get as int, to avoid NaN weirdnesses on some platforms
    ival_cell(vm.get_int(self_, offset as i32))
}

// long Component.getDouble(Slot)
pub fn sys_component_get_double(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let (self_, slot, type_id, offset) = slot_info(vm, params);

    if type_id != DOUBLE_TYPE_ID {
        access_error(vm, "getDouble", self_, slot);
        return 0;
    }

    vm.get_wide(self_, offset as i32)
}

// Str Component.getBuf(Slot)
pub fn sys_component_get_buf(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let (self_, slot, type_id, offset) = slot_info(vm, params);

    if type_id != BUF_TYPE_ID {
        return access_error(vm, "getBuf", self_, slot);
    }

    aval_cell(vm.get_inline(self_, offset as i32))
}

//////////////////////////////////////////////////////////////////////////
// Setters
//////////////////////////////////////////////////////////////////////////

// bool Component.setBool(Slot, bool)
pub fn sys_component_do_set_bool(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let (self_, slot, type_id, offset) = slot_info(vm, params);
    let val = vm.param(params, 2) as u8;

    // type check
    if type_id != BOOL_TYPE_ID {
        return access_error(vm, "setBool", self_, slot);
    }

    // short circuit if no change
    if vm.get_byte(self_, offset as i32) == val {
        return FALSE_CELL;
    }

    // update memory location
    vm.set_byte(self_, offset as i32, val);
    TRUE_CELL
}

// bool Component.doSetInt(Slot, int)
pub fn sys_component_do_set_int(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let (self_, slot, type_id, offset) = slot_info(vm, params);
    let val = vm.param_i(params, 2);

    // (the comparisons are done on ints, as in C: an out of range value
    // never equals the byte or short in memory)
    match type_id {
        BYTE_TYPE_ID => {
            if vm.get_byte(self_, offset as i32) as i32 == val {
                return FALSE_CELL;
            }
            vm.set_byte(self_, offset as i32, val as u8);
        }
        SHORT_TYPE_ID => {
            if vm.get_short(self_, offset as i32) as i32 == val {
                return FALSE_CELL;
            }
            vm.set_short(self_, offset as i32, val as u16);
        }
        INT_TYPE_ID => {
            if vm.get_int(self_, offset as i32) == val {
                return FALSE_CELL;
            }
            vm.set_int(self_, offset as i32, val);
        }
        _ => return access_error(vm, "setInt", self_, slot),
    }

    TRUE_CELL
}

// bool Component.doSetLong(Slot, long)
pub fn sys_component_do_set_long(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let (self_, slot, type_id, offset) = slot_info(vm, params);
    let val = vm.param_wide(params, 2);

    // type check
    if type_id != LONG_TYPE_ID {
        return access_error(vm, "setLong", self_, slot);
    }

    // short circuit if no change
    if vm.get_wide(self_, offset as i32) == val {
        return FALSE_CELL;
    }

    // update memory location
    vm.set_wide(self_, offset as i32, val);
    TRUE_CELL
}

// bool Component.doSetFloat(Slot, float)
pub fn sys_component_do_set_float(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let (self_, slot, type_id, offset) = slot_info(vm, params);
    let newval = vm.param_i(params, 2);

    // type check
    if type_id != FLOAT_TYPE_ID {
        return access_error(vm, "setFloat", self_, slot);
    }

    // get value as int, to avoid NaN weirdnesses on some platforms
    let oldval = vm.get_int(self_, offset as i32);

    // short circuit if no change - compare bits so NaN==NaN (Sedona spec)
    if oldval == newval {
        return FALSE_CELL;
    }

    // update memory location: setFloat() in the i386 build is an x87
    // flds/fstps round trip, which quiets a signalling NaN
    vm.set_int(self_, offset as i32, x87::f32_load(newval as u32) as i32);
    TRUE_CELL
}

// bool Component.doSetDouble(Slot, double)
pub fn sys_component_do_set_double(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let (self_, slot, type_id, offset) = slot_info(vm, params);
    let val = vm.param_wide(params, 2);

    // type check
    if type_id != DOUBLE_TYPE_ID {
        return access_error(vm, "setDouble", self_, slot);
    }

    if vm.get_wide(self_, offset as i32) == val {
        return FALSE_CELL;
    }

    // update memory location
    vm.set_wide(self_, offset as i32, val);
    TRUE_CELL
}

//////////////////////////////////////////////////////////////////////////
// Invokes
//////////////////////////////////////////////////////////////////////////

/// This function will return the method offset for an action.  All actions are
/// by definition virtual. When you obtain the slot handle of the slot parameter
/// for an action, the handle contains the vtable index for the action method -
/// not the method offset.
///
/// Given the code base, the instance object, and the vtable index, we can
/// lookup the method implementation for the action.
pub fn get_action_method(vm: &mut SedonaVm, self_: u32, vidx: u16) -> u16 {
    let vtable = vm.mem.load_u16(self_);
    let vtable = block2addr(vm.mem.code_base(), vtable);
    vm.mem.load_u16(vtable.wrapping_add(vidx as u32 * 2))
}

// void Component.invokeVoid(Slot)
pub fn sys_component_invoke_void(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let (self_, slot, type_id, vidx) = slot_info(vm, params);

    if type_id != VOID_TYPE_ID {
        return access_error(vm, "invokeVoid", self_, slot);
    }

    let method = get_action_method(vm, self_, vidx);
    vm.vm_call(method, &[self_]);

    NULL_CELL
}

// void Component.invokeBool(Slot, bool)
pub fn sys_component_invoke_bool(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let (self_, slot, type_id, vidx) = slot_info(vm, params);
    let val = vm.param(params, 2) as u8;

    if type_id != BOOL_TYPE_ID {
        return access_error(vm, "invokeBool", self_, slot);
    }

    let method = get_action_method(vm, self_, vidx);
    vm.vm_call(method, &[self_, val as u32]);

    NULL_CELL
}

// void Component.invokeInt(Slot, int)
pub fn sys_component_invoke_int(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let (self_, slot, type_id, vidx) = slot_info(vm, params);
    let val = vm.param(params, 2);

    if type_id != INT_TYPE_ID {
        return access_error(vm, "invokeInt", self_, slot);
    }

    let method = get_action_method(vm, self_, vidx);
    vm.vm_call(method, &[self_, val]);

    NULL_CELL
}

// void Component.invokeLong(Slot, long)
pub fn sys_component_invoke_long(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let (self_, slot, type_id, vidx) = slot_info(vm, params);
    let val = vm.param_wide(params, 2) as u64;

    if type_id != LONG_TYPE_ID {
        return access_error(vm, "invokeLong", self_, slot);
    }

    let method = get_action_method(vm, self_, vidx);
    vm.vm_call(method, &[self_, val as u32, (val >> 32) as u32]);

    NULL_CELL
}

// void Component.invokeFloat(Slot, float)
pub fn sys_component_invoke_float(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let (self_, slot, type_id, vidx) = slot_info(vm, params);
    let val = vm.param(params, 2);

    if type_id != FLOAT_TYPE_ID {
        return access_error(vm, "invokeFloat", self_, slot);
    }

    // `float val = params[2].fval; ... args[1].fval = val;` goes through
    // the x87 (flds/fstps) in the i386 build: a signalling NaN is quieted
    let val = x87::f32_load(val);
    let method = get_action_method(vm, self_, vidx);
    vm.vm_call(method, &[self_, val]);

    NULL_CELL
}

// void Component.invokeDouble(Slot, double)
pub fn sys_component_invoke_double(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let (self_, slot, type_id, vidx) = slot_info(vm, params);
    let val = vm.param_wide(params, 2) as u64;

    if type_id != DOUBLE_TYPE_ID {
        return access_error(vm, "invokeDouble", self_, slot);
    }

    let method = get_action_method(vm, self_, vidx);
    vm.vm_call(method, &[self_, val as u32, (val >> 32) as u32]);

    NULL_CELL
}

// void Component.invokeBuf(Slot, Buf)
pub fn sys_component_invoke_buf(vm: &mut SedonaVm, params: usize) -> NativeResult {
    let (self_, slot, type_id, vidx) = slot_info(vm, params);
    let val = vm.param(params, 2);

    if type_id != BUF_TYPE_ID {
        return access_error(vm, "invokeBuf", self_, slot);
    }

    let method = get_action_method(vm, self_, vidx);
    vm.vm_call(method, &[self_, val]);

    NULL_CELL
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::CODE_BASE;
    use crate::nativetable::NativeTable;

    #[test]
    fn set_float_quiets_a_signalling_nan() {
        // a float Type at block 4, a Slot of that type with handle 4 at block 8
        let mut code = vec![0u8; 64];
        code[16] = FLOAT_TYPE_ID;
        code[36..38].copy_from_slice(&4u16.to_le_bytes());
        code[38..40].copy_from_slice(&4u16.to_le_bytes());
        let mut vm = SedonaVm::new(&code, NativeTable::new(), Box::new(std::io::sink()));
        let comp = vm.mem.malloc(16);
        vm.stack[0] = comp;
        vm.stack[1] = CODE_BASE + 32;
        vm.stack[2] = 0x7f80_0001;
        assert_eq!(sys_component_do_set_float(&mut vm, 0), TRUE_CELL);
        assert_eq!(vm.get_int(comp, 4) as u32, 0x7fc0_0001);
        // the stored bits differ from the new ones, so it changes every time
        assert_eq!(sys_component_do_set_float(&mut vm, 0), TRUE_CELL);
        // quiet NaNs and numbers are stored as they are
        vm.stack[2] = 0x7fc0_0000;
        assert_eq!(sys_component_do_set_float(&mut vm, 0), TRUE_CELL);
        assert_eq!(sys_component_do_set_float(&mut vm, 0), FALSE_CELL);
        vm.stack[2] = 1.5f32.to_bits();
        assert_eq!(sys_component_do_set_float(&mut vm, 0), TRUE_CELL);
        assert_eq!(vm.get_float(comp, 4), 1.5);
        assert_eq!(vm.mem.fault, None);
    }
}
