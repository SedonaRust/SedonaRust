//! Runs small hand-assembled scode images and compares what `svm` prints
//! and returns with what the original 32-bit C VM does for the very same
//! image files.
//!
//! The expectations are in `tests/golden/scode_images.txt`, produced by the
//! original (`bin/svm32` under qemu, see README.md):
//!
//! ```sh
//! SVM_DUMP_IMAGES=/some/dir cargo test -p sedona-vm --test scode_images dump_images -- --ignored
//! # in /some/dir, for each <name>.scode, in the order of names.txt:
//! #   echo "### <name>"; qemu-i386 svm32 <name>.scode [args]; echo "exit=$?"
//! ```
//!
//! Images the original cannot survive (it dies of a signal) are in
//! `port_specific_errors` with the port's own behaviour.

mod common;

use common::*;
use sedona_vm::errorcodes::*;
use sedona_vm::scode::*;

struct Case {
    name: &'static str,
    image: Vec<u8>,
}

fn case(name: &'static str, image: Vec<u8>) -> Case {
    Case { name, image }
}

/// `x; ReturnPop` as main: the VM exits with x.
fn ret(name: &'static str, body: &[u8]) -> Case {
    case(name, main_image(&[body, &[ReturnPop]].concat()))
}

fn f32_const(img: &mut Image, f: f32) -> u16 {
    img.block(&f.to_bits().to_le_bytes())
}

fn cases() -> Vec<Case> {
    let mut v = Vec::new();

    // main's result is the exit code
    v.push(ret("ret0", &[LoadI0]));
    v.push(ret("ret42", &[LoadIntU1, 42]));
    v.push(ret("retU2", &[&[LoadIntU2][..], &u2(300)].concat()));
    v.push(ret("retM1", &[LoadIM1]));
    // a void main returns the cell under its arguments: the 0xffffffff
    // vmEntry puts at the stack base
    v.push(case("retVoid", main_image(&[ReturnVoid])));
    // a wide return from main is 0
    v.push(case("retWide", main_image(&[LoadL1, ReturnPopWide])));

    // int math
    v.push(ret("intDiv", &[LoadIntU1, 7, IntNeg, LoadI2, IntDiv, IntNeg])); // -(-7/2) = 3
    v.push(ret("intMod", &[LoadIntU1, 7, IntNeg, LoadI2, IntMod, IntNeg])); // -(-7%2) = 1
    v.push(ret("intShiftL33", &[LoadI1, LoadIntU1, 33, IntShiftL]));
    v.push(ret("intShiftR33", &[LoadIM1, LoadIntU1, 33, IntShiftR, IntNeg]));
    v.push(ret("intShiftRSigned", &[LoadIntU1, 64, IntNeg, LoadI3, IntShiftR, IntNeg])); // -(-64>>3) = 8
    v.push(ret("intOverflow", &[LoadIM1, LoadI1, IntShiftR, LoadI1, IntAdd, LoadIntU1, 31, IntShiftR, IntNeg])); // -((MAX+1)>>31) = 1
    v.push(ret("intMulWrap", &[&[LoadIntU2][..], &u2(0xffff), &[Dup, IntMul, Dup, IntMul, LoadIntU1, 12, IntShiftR, LoadIntU1, 255, IntAnd]].concat()));
    v.push(ret("intNegMin", &[LoadI1, LoadIntU1, 31, IntShiftL, IntNeg, LoadIntU1, 31, IntShiftR, IntNeg]));
    v.push(ret("intIncDecNot", &[LoadI5, IntInc, IntInc, IntDec, IntNot, IntNeg])); // -(~6) = 7

    // long math; a long is two cells
    v.push(ret("longAdd", &[LoadL1, LoadL1, LongAdd, LongToInt]));
    v.push(ret("longShiftL32", &[LoadL1, LoadIntU1, 32, LongShiftL, LoadIntU1, 30, LongShiftR, LongToInt])); // 4
    v.push(ret("longShiftL65", &[LoadL1, LoadIntU1, 65, LongShiftL, LongToInt]));
    v.push(ret("longShiftL33", &[LoadL1, LoadIntU1, 33, LongShiftL, LongToInt, LoadI5, IntAdd]));
    v.push(ret("longShiftR", &[LoadL1, LongNeg, LoadIntU1, 60, LongShiftR, LongToInt, IntNeg])); // -(-1L>>60) = 1
    v.push(ret("longMulDiv", &[LoadI3, IntToLong, LoadI5, IntToLong, LongMul, LoadI2, IntToLong, LongDiv, LongToInt])); // 7
    v.push(ret("longMod", &[LoadIntU1, 17, IntNeg, IntToLong, LoadI5, IntToLong, LongMod, LongToInt, IntNeg])); // 2
    v.push(ret("longCmp", &[LoadL1, LoadL0, LongGt, LoadL0, LoadL1, LongLt, IntAdd, LoadL1, LoadL1, LongEq, IntAdd])); // 3
    v.push(ret("longNot", &[LoadL0, LongNot, LongNeg, LongToInt])); // 1
    v.push(ret("intToLongSign", &[LoadIM1, IntToLong, LoadIntU1, 40, LongShiftR, LongToInt, IntNeg])); // 1

    // float / double
    v.push(ret("floatMath", &[LoadF1, LoadF1, FloatAdd, LoadF1, FloatAdd, FloatToInt])); // 3
    v.push(ret("floatDivZero", &[LoadF1, LoadF0, FloatDiv, LoadF1, FloatGt])); // inf > 1
    v.push(ret("floatNanEq", &[LoadNullFloat, LoadNullFloat, FloatEq, LoadNullFloat, LoadNullFloat, FloatNotEq, IntAdd])); // 1 + 0
    v.push(ret("floatNanCmp", &[LoadNullFloat, LoadF0, FloatEq, LoadNullFloat, LoadF0, FloatNotEq, LoadI1, IntShiftL, IntAdd, LoadNullFloat, LoadF0, FloatLt, LoadI2, IntShiftL, IntAdd])); // 2
    v.push(ret("doubleMath", &[LoadD1, LoadD1, DoubleAdd, LoadD1, DoubleAdd, LoadD1, DoubleSub, DoubleToInt])); // 2
    v.push(ret("doubleNanEq", &[LoadNullDouble, LoadNullDouble, DoubleEq, LoadNullDouble, LoadD0, DoubleNotEq, IntAdd])); // 2
    v.push(ret("doubleCmp", &[LoadD1, LoadD0, DoubleGt, LoadD0, LoadD1, DoubleLtEq, IntAdd, LoadD0, LoadD1, DoubleGtEq, IntAdd])); // 2

    // casts; out of range and NaN conversions to int
    v.push(ret("nanToInt", &[LoadNullFloat, FloatToInt, LoadIntU1, 31, IntShiftR, IntNeg]));
    v.push(ret("nanToIntLow", &[LoadNullFloat, FloatToInt, LoadIntU1, 255, IntAnd]));
    v.push(ret("nanToLong", &[LoadNullFloat, FloatToLong, LoadIntU1, 63, LongShiftR, LongToInt, IntNeg]));
    v.push(ret("nanToLongLow", &[LoadNullFloat, FloatToLong, LongToInt, LoadIntU1, 255, IntAnd]));
    v.push(ret("dnanToInt", &[LoadNullDouble, DoubleToInt, LoadIntU1, 31, IntShiftR, IntNeg]));
    v.push(ret("dnanToLong", &[LoadNullDouble, DoubleToLong, LoadIntU1, 63, LongShiftR, LongToInt, IntNeg]));
    for (name, f) in [("bigFloatToInt", 3e9f32), ("negBigFloatToInt", -3e9), ("hugeFloatToInt", 1e30), ("float2p31ToInt", 2147483648.0)] {
        let mut img = Image::new(16);
        let c = f32_const(&mut img, f);
        // -(x >> 31) + (x & 3) * 2: 1 for 0x80000000
        v.push(case(name, img.main(0, &[&[LoadFloat][..], &u2(c), &[FloatToInt, Dup, LoadIntU1, 31, IntShiftR, IntNeg, DupDown2, Pop, LoadI3, IntAnd, LoadI1, IntShiftL, IntAdd, ReturnPop]].concat())));
    }
    for (name, f) in [("bigFloatToLong", 1e19f32), ("negBigFloatToLong", -1e19), ("float2p40ToLong", 1099511627776.0)] {
        let mut img = Image::new(16);
        let c = f32_const(&mut img, f);
        // (x >> 38) & 7 is 4 for 2^40; + ((x >> 61) & 7) * 8 is 32 for 0x8000000000000000
        v.push(case(name, img.main(2, &[&[LoadFloat][..], &u2(c), &[FloatToLong, StoreLocalWide, 0, LoadLocalWide, 0, LoadIntU1, 61, LongShiftR, LongToInt, LoadIntU1, 7, IntAnd, LoadI3, IntShiftL, LoadLocalWide, 0, LoadIntU1, 38, LongShiftR, LongToInt, LoadIntU1, 7, IntAnd, IntAdd, ReturnPop]].concat())));
    }
    {
        let mut img = Image::new(16);
        let c = f32_const(&mut img, -7.9);
        v.push(case("floatTruncates", img.main(0, &[&[LoadFloat][..], &u2(c), &[FloatToInt, IntNeg, ReturnPop]].concat()))); // 7
    }
    {
        // long const 0x1_0000_0003 -> float -> long -> int low bits
        let mut img = Image::new(16);
        let c = img.block(&0x1_0000_0003u64.to_le_bytes());
        v.push(case("longConstToFloat", img.main(0, &[&[LoadLong][..], &u2(c), &[LongToFloat, FloatToLong, LoadIntU1, 32, LongShiftR, LongToInt, ReturnPop]].concat()))); // 1
    }
    v.push(ret("intToDouble", &[LoadI5, IntToDouble, DoubleToFloat, FloatToDouble, DoubleToLong, LongToDouble, DoubleToInt]));

    // stack manipulation
    v.push(ret("dupDown2", &[LoadI1, LoadI2, DupDown2, IntAdd, LoadI2, IntShiftL, IntAdd])); // 2 + (1+2)*4 = 14
    v.push(ret("dupDown3", &[LoadI1, LoadI2, LoadI3, DupDown3, IntAdd, IntAdd, LoadI3, IntShiftL, IntAdd])); // 3 + 6*8 = 51
    // [a, long] -> [long, a, long]
    v.push(ret("dup2Down2", &[LoadI5, LoadL1, Dup2Down2, LongToInt, IntAdd, IntToLong, LongAdd, LongToInt])); // 1 + (5+1) = 7
    // [a, b, long] -> [long, a, b, long]
    v.push(ret("dup2Down3", &[LoadI4, LoadI5, LoadL1, Dup2Down3, LongToInt, IntAdd, IntAdd, IntToLong, LongAdd, LongToInt])); // 1 + (4+5+1) = 11
    v.push(ret("dup2", &[LoadL1, Dup2, LongAdd, LongToInt]));

    // jumps, switch
    v.push(ret("jumps", &[LoadI0, JumpZero, 4, LoadI5, ReturnPop, LoadI1, JumpNonZero, 4, LoadI4, ReturnPop, LoadI2, LoadI3, JumpIntLt, 4, LoadI3, ReturnPop, Jump, 2, LoadIntU1, 9]));
    {
        // switch (x) { 0: ret 10; 1: ret 11 } ret 12, for x = 1, 2 and -1
        for (name, x) in [("switch1", vec![LoadI1]), ("switch2", vec![LoadI2]), ("switchNeg", vec![LoadIM1])] {
            let body = [&x[..], &[Switch], &u2(2), &u2(7), &u2(10), &[LoadIntU1, 12, ReturnPop, LoadIntU1, 10, ReturnPop, LoadIntU1, 11]].concat();
            v.push(ret(name, &body));
        }
    }

    // locals and params: main(args, argsLen) returns argsLen + local
    {
        let img = Image::new(16).main(3, &[LoadIntU1, 20, StoreLocal2, LoadParam1, LoadLocal2, IntAdd, ReturnPop]);
        v.push(case("paramsLocals", img));
    }
    {
        // wide local and param
        let mut img = Image::new(16);
        let m = img.method(3, 2, &[LoadParamWide, 1, StoreLocalWide, 0, LoadLocalWide, 0, LoadParam0, IntToLong, LongAdd, ReturnPopWide]);
        let body = [&[LoadI4, LoadL1, Call][..], &u2(m), &[LongToInt, ReturnPop]].concat();
        v.push(case("wideCall", img.main(0, &body))); // 5
    }
    {
        // Call a method which returns nothing, then one returning an int
        let mut img = Image::new(16);
        let void_m = img.method(1, 1, &[LoadParam0, StoreLocal0, ReturnVoid]);
        let int_m = img.method(2, 0, &[LoadParam0, LoadParam1, IntSub, ReturnPop]);
        let body = [&[LoadI5, Call][..], &u2(void_m), &[LoadIntU1, 9, LoadI3, Call], &u2(int_m), &[ReturnPop]].concat();
        v.push(case("calls", img.main(0, &body))); // 6
    }

    // static data: fields of every width, arrays, inline fields
    {
        let body = [
            &[LoadDataAddr, LoadIntU1, 200, Store8BitFieldU1, 3][..],
            &[LoadDataAddr, LoadIntU2],
            &u2(0xfedc),
            &[Store16BitFieldU1, 4],
            &[LoadDataAddr, LoadIM1, Store32BitFieldU1, 8],
            &[LoadDataAddr, LoadL1, LongNeg, Store64BitFieldU2],
            &u2(16),
            // 200 + (0xfedc & 0xff) - (-1) - (int)(-1L) = 200 + 220 + 1 + 1
            &[LoadDataAddr, Load8BitFieldU1, 3],
            &[LoadDataAddr, Load16BitFieldU1, 4, LoadIntU1, 255, IntAnd, IntAdd],
            &[LoadDataAddr, Load32BitFieldU1, 8, IntSub],
            &[LoadDataAddr, Load64BitFieldU2],
            &u2(16),
            &[LongToInt, IntSub],
            // byte array view of the 16 bit field: data[5] = 0xfe
            &[LoadDataAddr, LoadI5, Load8BitArray, IntAdd],
            &[LoadIntU2],
            &u2(600),
            &[IntSub, ReturnPop],
        ]
        .concat();
        v.push(case("dataFields", Image::new(32).main(0, &body))); // 422 + 254 - 600 = 76
    }
    {
        // arrays of every width in the data segment
        let body = [
            &[LoadDataAddr, LoadI1, LoadIntU1, 7, Store8BitArray][..],
            &[LoadDataAddr, LoadI2, LoadIntU1, 8, Store16BitArray],
            &[LoadDataAddr, LoadI2, LoadIntU1, 9, Store32BitArray],
            &[LoadDataAddr, LoadI2, LoadL1, Store64BitArray],
            &[LoadDataAddr, LoadI3, LoadDataAddr, StoreRefArray],
            &[LoadDataAddr, LoadI1, Load8BitArray],
            &[LoadDataAddr, LoadI2, Load16BitArray, IntAdd],
            &[LoadDataAddr, LoadI2, Load32BitArray, IntAdd],
            &[LoadDataAddr, LoadI2, Load64BitArray, LongToInt, IntAdd],
            // data[3] as ref == data
            &[LoadDataAddr, LoadI3, LoadRefArray, LoadDataAddr, ObjEq, IntAdd],
            // &data[2] as int[] == data + 8 == inline field 8
            &[LoadDataAddr, LoadI2, Add32BitArray, LoadDataInlineFieldU1, 8, ObjEq, IntAdd],
            &[LoadDataAddr, LoadI1, Add64BitArray, LoadDataAddr, LoadInlineFieldU1, 8, ObjEq, IntAdd],
            &[LoadDataAddr, LoadI4, Add16BitArray, LoadDataAddr, LoadI2, AddRefArray, ObjEq, IntAdd],
            &[LoadDataAddr, LoadI4, Add8BitArray, LoadDataAddr, ObjNotEq, IntAdd],
            &[ReturnPop],
        ]
        .concat();
        v.push(case("dataArrays", Image::new(64).main(0, &body))); // 7+8+9+1+1+1+1+1+1 = 30
    }
    {
        // const fields: block index -> address, 0 -> null
        let mut img = Image::new(16);
        let s = img.str("AB");
        let obj = img.block(&[u2(s), u2(0)].concat());
        let body = [
            &[LoadBuf][..],
            &u2(obj),
            &[LoadConstFieldU1, 0, LoadI1, Load8BitArray], // 'B' = 66
            &[LoadBuf],
            &u2(obj),
            &[LoadConstFieldU1, 2, LoadNull, ObjEq, IntAdd], // + 1
            &[LoadBuf],
            &u2(obj),
            &[LoadI0, LoadConstArray, LoadI0, Load8BitArray, IntAdd], // + 'A' = 65
            &[LoadConstStatic],
            &u2(0),
            &[LoadNull, ObjEq, IntAdd], // + 1
            &[LoadConstStatic],
            &u2(s),
            &[LoadStr],
            &u2(s),
            &[ObjEq, IntAdd, ReturnPop], // + 1
        ]
        .concat();
        v.push(case("constFields", img.main(0, &body))); // 134
    }
    {
        // InitArray: 3 refs to 3 objects of 8 bytes laid out behind them
        let body = [
            &[LoadDataAddr, LoadI3, LoadIntU1, 8, InitArray][..],
            &[LoadDataAddr, LoadI2, LoadRefArray, LoadDataAddr, LoadInlineFieldU1, 28, ObjEq],
            &[LoadDataAddr, LoadI0, LoadRefArray, LoadDataAddr, LoadInlineFieldU1, 12, ObjEq, IntAdd],
            &[ReturnPop],
        ]
        .concat();
        v.push(case("initArray", Image::new(64).main(0, &body))); // 2
    }
    {
        // virtual call through the vtable an object's first field names
        let mut img = Image::new(16);
        let m0 = img.method(1, 0, &[LoadIntU1, 30, ReturnPop]);
        let m1 = img.method(2, 0, &[LoadParam1, LoadI1, IntAdd, ReturnPop]);
        let vtable = img.block(&[u2(m0), u2(m1)].concat());
        let body = [
            &[LoadDataAddr, InitVirt][..],
            &u2(vtable),
            &[LoadDataAddr, InitComp],
            &u2(0x1234),
            &[LoadDataAddr, CallVirtual],
            &u2(0),
            &[1],
            &[LoadDataAddr, LoadIntU1, 40, CallVirtual],
            &u2(1),
            &[2, IntAdd],
            // vtable and comp type fields
            &[LoadDataAddr, Load16BitFieldU1, 2, LoadIntU1, 0xff, IntAnd, IntAdd],
            &[ReturnPop],
        ]
        .concat();
        v.push(case("callVirtual", img.main(0, &body))); // 30 + 41 + 0x34 = 123
    }
    {
        // LoadParam0Call and LoadParam0InlineField
        let mut img = Image::new(16);
        let callee = img.method(1, 0, &[LoadParam0, Load8BitFieldU1, 1, ReturnPop]);
        let s = img.str("xyz");
        let m = img.method(1, 0, &[&[LoadParam0Call][..], &u2(callee), &[LoadParam0InlineFieldU1, 2, Load8BitFieldU1, 0, IntAdd, ReturnPop]].concat());
        let body = [&[LoadStr][..], &u2(s), &[Call], &u2(m), &[ReturnPop]].concat();
        v.push(case("param0Call", img.main(0, &body))); // 'y' + 'z' = 243
    }

    // foreach over a byte array in the data segment: sum of 3 bytes
    {
        let body = [
            &[LoadDataAddr, LoadI0, LoadI4, Store8BitArray][..],
            &[LoadDataAddr, LoadI1, LoadI5, Store8BitArray],
            &[LoadDataAddr, LoadI2, LoadIntU1, 6, Store8BitArray],
            &[LoadI0, StoreLocal0],
            // array, length, counter(-1)
            &[LoadDataAddr, LoadI3, LoadIM1],
            // 0: Foreach +8 (exit), 2..5: body, 6: Jump -6 (back to Foreach)
            &[Foreach, 8, Load8BitArray, LoadLocal0, IntAdd, StoreLocal0, Jump, 0xfau8],
            &[Pop3, LoadLocal0, ReturnPop],
        ]
        .concat();
        v.push(case("foreach", Image::new(16).main(1, &body))); // 15
    }

    // asserts: counted, failures reported through onAssertFailure
    v.push(case("assertPass", main_image(&[LoadI1, Assert, 5, 0, LoadI2, Assert, 6, 0, LoadI0, ReturnPop])));
    v.push(case("assertFail", main_image(&[&[LoadI0, Assert][..], &u2(777), &[LoadI1, Assert, 9, 0, LoadNull, Assert, 10, 0, LoadI0, ReturnPop]].concat())));
    {
        let mut img = Image::new(16);
        let meta = img.meta_slot("kit", "Type", "main");
        v.push(case("assertFailNamed", img.main(0, &[&meta[..], &[Nop, LoadI0, Assert, 12, 0, LoadI0, ReturnPop]].concat())));
    }

    // error codes
    {
        // null pointer in a nested, named method
        let mut img = Image::new(16);
        let inner_meta = img.meta_slot("demo", "Thing", "poke");
        let inner = img.method(1, 0, &[&inner_meta[..], &[LoadParam0, LoadIntU1, 1, Store8BitFieldU1, 4, ReturnVoid]].concat());
        let outer_meta = img.meta_slot("demo", "Thing", "run");
        let outer = img.method(0, 0, &[&outer_meta[..], &[LoadNull, Call], &u2(inner), &[ReturnVoid]].concat());
        v.push(case("nullPointer", img.main(0, &[&[Call][..], &u2(outer), &[LoadI0, ReturnPop]].concat())));
    }
    v.push(case("nullPointerUnnamed", main_image(&[LoadNull, Load32BitFieldU1, 0, ReturnPop])));
    v.push(case("nullArray", main_image(&[LoadNull, LoadI0, LoadI1, Store8BitArray, LoadI0, ReturnPop])));
    v.push(case("nullWideStore", main_image(&[LoadNull, LoadL1, Store64BitFieldU1, 0, LoadI0, ReturnPop])));
    {
        // unbounded recursion
        let mut img = Image::new(16);
        let meta = img.meta_slot("demo", "Thing", "recurse");
        let bix = img.next_block();
        let m = img.method(0, 4, &[&meta[..], &[Call], &u2(bix), &[ReturnVoid]].concat());
        assert_eq!(m, bix);
        v.push(case("stackOverflow", img.main(0, &[&[Call][..], &u2(m), &[LoadI0, ReturnPop]].concat())));
    }
    v.push(case("missingNativeKit", main_image(&[&call_native(1, 0, 0)[..], &[ReturnPop]].concat())));
    v.push(case("missingNativeId", main_image(&[&call_native(0, 62, 0)[..], &[ReturnPop]].concat())));
    v.push(case("missingNativeWide", main_image(&[CallNativeWide, 0, 200, 0, LongToInt, ReturnPop])));
    v.push(case("unknownOpcodeCast", main_image(&[Cast, 0, 0])));
    v.push(case("unknownOpcode239", main_image(&[LoadSlotId, 0, 0])));
    v.push(case("unknownOpcode250", main_image(&[250])));
    {
        // main must take two parameter cells
        let mut img = Image::new(16);
        let m = img.method(1, 0, &[LoadI0, ReturnPop]);
        img.set_main(m);
        v.push(case("invalidMethodParams", img.finish()));
    }
    {
        let mut bad = main_image(&[LoadI0, ReturnPop]);
        bad[0] = 0x08;
        v.push(case("badMagic", bad));
        let mut bad = main_image(&[LoadI0, ReturnPop]);
        bad[5] = 4;
        v.push(case("badVersion", bad));
        let mut bad = main_image(&[LoadI0, ReturnPop]);
        bad[6] = 1;
        v.push(case("badBlockSize", bad));
        let mut bad = main_image(&[LoadI0, ReturnPop]);
        bad[7] = 8;
        v.push(case("badRefSize", bad));
        let mut bad = main_image(&[LoadI0, ReturnPop]);
        bad[8] += 4;
        v.push(case("badCodeSize", bad));
    }

    // yield / hibernate: main returns the special code, resume returns 0
    // (not yield: the original's main.c declares sys_Sys_sleep as a void
    // function, a mismatch with its Cell return which crashes the i386 build)
    v.push(case("hibernate", special_image(ERR_HIBERNATE)));
    v.push(ret("restart", &[LoadIntU1, ERR_RESTART as u8]));

    // sys natives
    {
        // Sys.malloc, Sys.setBytes, Sys.copy, Sys.compareBytes, andBytes, orBytes, Sys.free
        let body = [
            &[LoadIntU1, 16][..],
            &call_native(0, 2, 1), // a = malloc(16), zeroed
            &[StoreLocal0],
            &[LoadIntU1, 16],
            &call_native(0, 2, 1), // b = malloc(16)
            &[StoreLocal1],
            &[LoadIntU1, 0x5a, LoadLocal0, LoadI2, LoadI4, CallNativeVoid, 0, 17, 4], // setBytes(0x5a, a, 2, 4)
            &[LoadLocal0, LoadI2, LoadLocal1, LoadI3, LoadI4, CallNativeVoid, 0, 1, 5], // copy(a, 2, b, 3, 4)
            &[LoadIntU1, 0x0f, LoadLocal1, LoadI3, LoadI2, CallNativeVoid, 0, 18, 4], // andBytes(0x0f, b, 3, 2)
            &[LoadIntU1, 0x80, LoadLocal1, LoadI5, LoadI1, CallNativeVoid, 0, 19, 4], // orBytes(0x80, b, 5, 1)
            // b = 00 00 00 0a 0a da 5a 00
            &[LoadLocal1, LoadI3, Load8BitArray], // 10
            &[LoadLocal1, LoadI5, Load8BitArray, IntAdd], // + 218
            &[LoadLocal1, LoadIntU1, 6, Load8BitArray, IntAdd], // + 90
            &[LoadLocal1, LoadIntU1, 7, Load8BitArray, IntAdd], // + 0
            // compareBytes(a, 2, b, 3, 2) = 1 (5a > 0a); (b, 0, a, 0, 2) = 0; (b, 3, a, 2, 1) = -1
            &[LoadLocal0, LoadI2, LoadLocal1, LoadI3, LoadI2],
            &call_native(0, 16, 5),
            &[IntAdd],
            &[LoadLocal1, LoadI0, LoadLocal0, LoadI0, LoadI2],
            &call_native(0, 16, 5),
            &[IntAdd],
            &[LoadLocal1, LoadI3, LoadLocal0, LoadI2, LoadI1],
            &call_native(0, 16, 5),
            &[LoadI2, IntShiftL, IntSub], // - (-1 << 2)
            &[LoadLocal0, CallNativeVoid, 0, 3, 1], // free(a)
            &[LoadNull, CallNativeVoid, 0, 3, 1], // free(null)
            &[LoadIntU2],
            &u2(300),
            &[IntSub, ReturnPop],
        ]
        .concat();
        v.push(case("sysBytes", Image::new(16).main(2, &body))); // 10+218+90+1+4-300 = 23
    }
    {
        // Sys.malloc(-1) fails with null
        let body = [&[LoadIM1][..], &call_native(0, 2, 1), &[LoadNull, ObjEq, ReturnPop]].concat();
        v.push(case("sysMallocFail", main_image(&body)));
    }
    {
        // number formatting natives, printed with StdOutStream.doWriteBytes / doWrite
        fn print(len: u8) -> Vec<u8> {
            // (str on stack) -> doWriteBytes(str, 0, len); doWrite(' ')
            [&[LoadI0, LoadIntU1, len][..], &call_native(0, 42, 3), &[Pop, LoadIntU1, b' '], &call_native(0, 41, 1), &[Pop]].concat()
        }
        let mut img = Image::new(16);
        let f = f32_const(&mut img, 1234.5677);
        let d = img.block(&(-0.000123456789f64).to_bits().to_le_bytes());
        let l = img.block(&(-1234567890123456789i64).to_le_bytes());
        let i = img.block(&(-2147483648i32).to_le_bytes());
        let body = [
            &[LoadInt][..],
            &u2(i),
            &call_native(0, 4, 1), // intStr
            &print(11),
            &[LoadInt],
            &u2(i),
            &call_native(0, 5, 1), // hexStr
            &print(8),
            &[LoadLong],
            &u2(l),
            &call_native(0, 6, 2), // longStr
            &print(20),
            &[LoadLong],
            &u2(l),
            &call_native(0, 7, 2), // longHexStr
            &print(16),
            &[LoadFloat],
            &u2(f),
            &call_native(0, 8, 1), // floatStr
            &print(11),
            &[LoadDouble],
            &u2(d),
            &call_native(0, 9, 2), // doubleStr
            &print(9),
            &[LoadNullFloat],
            &call_native(0, 8, 1),
            &print(3),
            &[LoadF1, LoadF0, FloatDiv, FloatNeg],
            &call_native(0, 8, 1),
            &print(4),
            // the result is a C string: the byte after it is 0
            &[LoadI5],
            &call_native(0, 4, 1),
            &[LoadI1, Load8BitArray, LoadIntU1, b'\n'],
            &call_native(0, 41, 1),
            &[Pop, CallNativeVoid, 0, 43, 0, ReturnPop],
        ]
        .concat();
        v.push(case("sysStr", img.main(0, &body)));
    }
    {
        // float <-> bits, double <-> bits (wide natives)
        let body = [
            &[LoadF1][..],
            &call_native(0, 10, 1), // floatToBits(1f) = 0x3f800000
            &[LoadIntU1, 24, IntShiftR], // 0x3f
            &[LoadD1, CallNativeWide, 0, 11, 2], // doubleToBits(1d) = 0x3ff0000000000000
            &[LoadIntU1, 52, LongShiftR, LongToInt, IntAdd], // + 0x3ff
            &[LoadL1, LoadIntU1, 62, LongShiftL, CallNativeWide, 0, 13, 2, DoubleToInt, IntAdd], // bitsToDouble(1L<<62) = 2.0
            &[LoadI1, LoadIntU1, 30, IntShiftL],
            &call_native(0, 12, 1), // bitsToFloat(1<<30) = 2f
            &[FloatToInt, IntAdd],
            &[LoadIntU2],
            &u2(1000),
            &[IntSub, ReturnPop],
        ]
        .concat();
        v.push(case("sysBits", main_image(&body))); // 63 + 1023 + 2 + 2 - 1000 = 90
    }
    {
        // x87 float/double semantics, printed as bits: the invalid-operation
        // NaN is negative, NaN operands propagate by significand, negation
        // quiets a signalling NaN, doubles are rounded twice
        fn print(len: u8) -> Vec<u8> {
            [&[LoadI0, LoadIntU1, len][..], &call_native(0, 42, 3), &[Pop, LoadIntU1, b' '], &call_native(0, 41, 1), &[Pop]].concat()
        }
        let fbits = || [&call_native(0, 10, 1)[..], &call_native(0, 5, 1), &print(8)].concat();
        let dbits = || [&[CallNativeWide, 0, 11, 2][..], &call_native(0, 7, 2), &print(16)].concat();
        let mut img = Image::new(16);
        let f_snan = img.block(&0x7f80_0001u32.to_le_bytes());
        let f_q1 = img.block(&0x7fc0_0001u32.to_le_bytes());
        let f_q2 = img.block(&0x7fc0_0002u32.to_le_bytes());
        let d_tiny = img.block(&0x3ca0_0000_0000_0001u64.to_le_bytes());
        let d_snan = img.block(&0x7ff0_0000_0000_0001u64.to_le_bytes());
        let d_q1 = img.block(&0xfff8_0000_0000_0001u64.to_le_bytes());
        let d_q2 = img.block(&0x7ff8_0000_0000_0002u64.to_le_bytes());
        let body = [
            &[LoadF0, LoadF0, FloatDiv][..],
            &fbits(),
            &[LoadInt],
            &u2(f_snan),
            &[FloatNeg],
            &fbits(),
            &[LoadInt],
            &u2(f_q1),
            &[LoadInt],
            &u2(f_q2),
            &[FloatAdd],
            &fbits(),
            &[LoadInt],
            &u2(f_q2),
            &[LoadInt],
            &u2(f_q1),
            &[FloatMul],
            &fbits(),
            &[LoadD0, LoadD0, DoubleDiv],
            &dbits(),
            &[LoadD1, LoadLong],
            &u2(d_tiny),
            &[DoubleAdd],
            &dbits(),
            &[LoadLong],
            &u2(d_snan),
            &[DoubleNeg],
            &dbits(),
            &[LoadLong],
            &u2(d_q1),
            &[LoadLong],
            &u2(d_q2),
            &[DoubleSub],
            &dbits(),
            &[LoadIntU1, b'\n'],
            &call_native(0, 41, 1),
            &[Pop, LoadI0, ReturnPop],
        ]
        .concat();
        v.push(case("floatX87", img.main(0, &body)));
    }
    {
        // Sys.scodeAddr() is the code base: byte 4 is the major version; Str.fromBytes
        let mut img = Image::new(16);
        let s = img.str("0123");
        let body = [
            &call_native(0, 20, 0)[..],
            &[Load8BitFieldU1, 5], // minor version 5
            &[LoadStr],
            &u2(s),
            &[LoadI2],
            &call_native(0, 56, 2), // Str.fromBytes(s, 2)
            &[Load8BitFieldU1, 0, IntAdd, ReturnPop], // + '2'
        ]
        .concat();
        v.push(case("sysScodeAddr", img.main(0, &body))); // 55
    }
    {
        // Sys.platformType(), PlatformService.doPlatformId(), getPlatVersion()
        let print = |len: u8| [&[LoadI0, LoadIntU1, len][..], &call_native(0, 42, 3), &[Pop, LoadIntU1, b'\n'], &call_native(0, 41, 1), &[Pop]].concat();
        let body = [&call_native(0, 0, 0)[..], &print(20), &call_native(0, 57, 0), &print(27), &call_native(0, 58, 0), &print(6), &[LoadI0, ReturnPop]].concat();
        v.push(case("sysPlatform", main_image(&body)));
    }
    {
        // Sys.rand() is never seeded; Sys.ticks() is positive; Sys.sleep
        let body = [
            &call_native(0, 21, 0)[..],
            &[LoadIntU1, 255, IntAnd], // 1804289383 & 255 = 103
            &call_native(0, 21, 0),
            &[LoadIntU1, 255, IntAnd, IntAdd], // + (846930886 & 255 = 198)
            &[CallNativeWide, 0, 14, 0, LoadL0, LongGt, IntAdd], // + 1
            &[LoadL1, LongNeg, CallNativeVoid, 0, 15, 2], // sleep(-1ns)
            &[LoadL1, CallNativeVoid, 0, 15, 2], // sleep(1ns)
            &[LoadIntU2],
            &u2(300),
            &[IntSub, ReturnPop],
        ]
        .concat();
        v.push(case("sysRandTicks", main_image(&body))); // 2
    }
    {
        // main's args: Str[] of the command line after the scode file
        let body = [
            &[LoadParam0, LoadI0, LoadRefArray, LoadI1, Load8BitArray][..], // args[0][1] = 'x'
            &[LoadParam0, LoadI1, LoadRefArray, LoadI0, Load8BitArray, IntAdd], // + args[1][0] = '7'
            &[LoadParam1, IntAdd, ReturnPop], // + 2
        ]
        .concat();
        v.push(case("mainArgs", main_image(&body))); // 120 + 55 + 2 = 177
    }
    {
        // Test.doMain with no test table
        let mut img = Image::new(16);
        let empty = img.str("");
        let body = [&[LoadStr][..], &u2(empty), &call_native(0, 55, 1), &[IntNeg, ReturnPop]].concat();
        v.push(case("testNoTable", img.main(0, &body)));
    }
    {
        // Test.doMain: two tests, one of which fails an assert and one which
        // dies of a null pointer; then run only the one matching a name
        let mut img = Image::new(16);
        let meta_a = img.meta_slot("demo", "ATest", "testOk");
        let test_a = img.method(0, 0, &[&meta_a[..], &[LoadI1, Assert, 3, 0, LoadI1, Assert, 4, 0, LoadI0, Assert, 5, 0, ReturnVoid]].concat());
        let meta_b = img.meta_slot("demo", "BTest", "testNull");
        let test_b = img.method(0, 0, &[&meta_b[..], &[LoadI1, Assert, 3, 0, LoadNull, Load8BitFieldU1, 0, Pop, LoadI1, Assert, 4, 0, ReturnVoid]].concat());
        let qa = u16::from_le_bytes([meta_a[1], meta_a[2]]);
        let qb = u16::from_le_bytes([meta_b[1], meta_b[2]]);
        let table = img.block(&[u2(2), u2(qa), u2(test_a), u2(qb), u2(test_b)].concat());
        img.code[18..20].copy_from_slice(&u2(table));
        let empty = img.str("");
        let name = img.str("BTest");
        let body = [&[LoadStr][..], &u2(empty), &call_native(0, 55, 1), &[Pop, LoadStr], &u2(name), &call_native(0, 55, 1), &[ReturnPop]].concat();
        v.push(case("testTable", img.main(0, &body)));
    }
    {
        // Type.malloc: sizeof 12 at type+8, init method at type+10
        let mut img = Image::new(16);
        let init = img.method(1, 0, &[LoadParam0, LoadIntU1, 77, Store8BitFieldU1, 11, ReturnVoid]);
        let typ = img.block(&[&[0u8; 8][..], &u2(12), &u2(init)].concat());
        let body = [&[LoadType][..], &u2(typ), &call_native(0, 40, 1), &[Dup, Load8BitFieldU1, 11, DupDown2, Pop, Load32BitFieldU1, 0, IntAdd, ReturnPop]].concat();
        v.push(case("typeMalloc", img.main(0, &body))); // 77
    }

    v
}

/// main returns the given special code, resume returns 0.
fn special_image(code: i32) -> Vec<u8> {
    let mut img = Image::new(16);
    let resume = img.method(2, 0, &[LoadI0, ReturnPop]);
    img.set_resume(resume);
    img.main(0, &[LoadIntU1, code as u8, ReturnPop])
}

fn args_of(name: &str) -> &'static [&'static str] {
    match name {
        "mainArgs" => &["-x", "7"],
        _ => &[],
    }
}

/// Write the images for a run of the original VM.
#[test]
#[ignore = "only to (re)generate tests/golden/scode_images.txt with the original VM"]
fn dump_images() {
    let dir = std::path::PathBuf::from(std::env::var("SVM_DUMP_IMAGES").expect("SVM_DUMP_IMAGES"));
    let mut names = String::new();
    for c in cases() {
        std::fs::write(dir.join(format!("{}.scode", c.name)), &c.image).unwrap();
        names.push_str(&format!("{} {}\n", c.name, args_of(c.name).join(" ")));
    }
    std::fs::write(dir.join("names.txt"), names).unwrap();
}

/// Parse the golden file: "### name", output lines, "exit=N".
fn golden() -> Vec<(String, String, i32)> {
    let text = include_str!("golden/scode_images.txt");
    let mut result = Vec::new();
    let mut cur: Option<(String, String)> = None;
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("### ") {
            cur = Some((name.to_string(), String::new()));
        } else if let Some(code) = line.strip_prefix("exit=") {
            let (name, out) = cur.take().expect("exit without case");
            result.push((name, out, code.parse().unwrap()));
        } else if let Some((_, out)) = cur.as_mut() {
            out.push_str(line);
            out.push('\n');
        }
    }
    result
}

/// Strip the banner from a golden section.
fn golden_body(out: &str) -> String {
    let tail = "refSize:   4\n\n";
    let at = out.find(tail).expect("banner in golden") + tail.len();
    normalize(&out[at..])
}

#[test]
fn same_as_the_original_vm() {
    let dir = scratch_dir("images");
    let golden = golden();
    let cases = cases();
    assert_eq!(
        golden.iter().map(|g| g.0.as_str()).collect::<Vec<_>>(),
        cases.iter().map(|c| c.name).collect::<Vec<_>>(),
        "golden file out of date"
    );
    let mut failures = Vec::new();
    for (c, (_, out, exit)) in cases.iter().zip(&golden) {
        let file = format!("{}.scode", c.name);
        std::fs::write(dir.join(&file), &c.image).unwrap();
        let mut args = vec![file.as_str()];
        args.extend_from_slice(args_of(c.name));
        let run = svm(&dir, &args);
        let expected = golden_body(out);
        if run.body() != expected || run.exit != *exit {
            failures.push(format!(
                "{}: exit {} (original {})\n--- svm\n{}--- original\n{}",
                c.name,
                run.exit,
                exit,
                run.body(),
                expected
            ));
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(failures.is_empty(), "{} of {} images differ:\n{}", failures.len(), cases.len(), failures.join("\n"));
}

/// A fault inside a nested vmCall (a native calling back into the VM) kills
/// the C process; the port must stop the whole run, not just the nested call.
#[test]
fn nested_faults_stop_the_run() {
    let dir = scratch_dir("nested-faults");
    let run = |name: &str, image: Vec<u8>| {
        let file = format!("{name}.scode");
        std::fs::write(dir.join(&file), image).unwrap();
        svm(&dir, &[&file])
    };

    // Type.malloc of a null Type: C segfaults reading sizeof at NULL+8;
    // the native must not go on to call a bogus initializer and return
    let r = run("nullTypeMalloc", main_image(&[&[LoadNull][..], &call_native(0, 40, 1), &[Pop, LoadIntU1, 42, ReturnPop]].concat()));
    assert_eq!(
        r.body(),
        "ERROR: Invalid memory access at 0x00000008\n  method: unknown\n  opcode: CallNative\n  stack:\n    unknown\nCannot run VM (103)\n"
    );
    assert_eq!(r.exit, ERR_INVALID_MEMORY_ACCESS);

    // Type.malloc of a Type whose initializer faults: reported in the
    // initializer, and main does not go on
    let mut img = Image::new(16);
    let meta = img.meta_slot("demo", "T", "_iInit");
    let init = img.method(1, 0, &[&meta[..], &[LoadIM1, LoadI0, Load8BitArray, Pop, ReturnVoid]].concat());
    let typ = img.block(&[&[0u8; 8][..], &u2(4), &u2(init)].concat());
    let r = run(
        "faultingInit",
        img.main(0, &[&[LoadType][..], &u2(typ), &call_native(0, 40, 1), &[Pop, LoadIntU1, 42, ReturnPop]].concat()),
    );
    assert_eq!(
        r.body(),
        "ERROR: Invalid memory access at 0xffffffff\n  method: demo::T._iInit\n  opcode: Load8BitArray\n  stack:\n    demo::T._iInit\nCannot run VM (103)\n"
    );
    assert_eq!(r.exit, ERR_INVALID_MEMORY_ACCESS);

    // the same for a divide by zero (SIGFPE in C)
    let mut img = Image::new(16);
    let init = img.method(1, 0, &[LoadI1, LoadI0, IntDiv, Pop, ReturnVoid]);
    let typ = img.block(&[&[0u8; 8][..], &u2(4), &u2(init)].concat());
    let r = run(
        "divZeroInit",
        img.main(0, &[&[LoadType][..], &u2(typ), &call_native(0, 40, 1), &[Pop, LoadIntU1, 42, ReturnPop]].concat()),
    );
    assert_eq!(
        r.body(),
        "ERROR: Divide by zero exception\n  method: unknown\n  opcode: IntDiv\n  stack:\n    unknown\nCannot run VM (104)\n"
    );
    assert_eq!(r.exit, ERR_DIVIDE_BY_ZERO);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Things the C VM does not survive: it is killed by SIGFPE / SIGSEGV.  The
/// port reports them and returns an error code of its own.
#[test]
fn port_specific_errors() {
    let dir = scratch_dir("port-errors");
    let run = |name: &str, image: Vec<u8>| {
        let file = format!("{name}.scode");
        std::fs::write(dir.join(&file), image).unwrap();
        svm(&dir, &[&file])
    };

    for (name, body) in [
        ("intDivZero", vec![LoadI1, LoadI0, IntDiv, ReturnPop]),
        ("intModZero", vec![LoadI1, LoadI0, IntMod, ReturnPop]),
        ("intDivMinM1", vec![LoadI1, LoadIntU1, 31, IntShiftL, LoadIM1, IntDiv, ReturnPop]),
        ("longDivZero", vec![LoadL1, LoadL0, LongDiv, LongToInt, ReturnPop]),
        ("longModZero", vec![LoadL1, LoadL0, LongMod, LongToInt, ReturnPop]),
    ] {
        let r = run(name, main_image(&body));
        let op = if name.starts_with("long") { &name[..7] } else { &name[..6] };
        let op = format!("{}{}", op[..1].to_uppercase(), &op[1..]);
        assert_eq!(
            r.body(),
            format!("ERROR: Divide by zero exception\n  method: unknown\n  opcode: {op}\n  stack:\n    unknown\nCannot run VM (104)\n"),
            "{name}"
        );
        assert_eq!(r.exit, ERR_DIVIDE_BY_ZERO, "{name}");
    }

    // LLONG_MIN / -1 wraps in libgcc's __divdi3
    let r = run("longDivMinM1", main_image(&[LoadL1, LoadIntU1, 63, LongShiftL, LoadL1, LongNeg, LongDiv, LoadIntU1, 63, LongShiftR, LongToInt, IntNeg, ReturnPop]));
    assert_eq!(r.exit, 1);

    // wild pointers: a store to and a load from addresses which are not memory
    let r = run("wildStore", main_image(&[LoadIntU1, 8, LoadI1, Store32BitFieldU1, 0, LoadI0, ReturnPop]));
    assert_eq!(
        r.body(),
        "ERROR: Invalid memory access at 0x00000008\n  method: unknown\n  opcode: Store32BitFieldU1\n  stack:\n    unknown\nCannot run VM (103)\n"
    );
    assert_eq!(r.exit, ERR_INVALID_MEMORY_ACCESS);

    let r = run("wildLoad", main_image(&[LoadIM1, LoadI0, Load8BitArray, ReturnPop]));
    assert_eq!(
        r.body(),
        "ERROR: Invalid memory access at 0xffffffff\n  method: unknown\n  opcode: Load8BitArray\n  stack:\n    unknown\nCannot run VM (103)\n"
    );
    assert_eq!(r.exit, ERR_INVALID_MEMORY_ACCESS);

    // a null `this` in a virtual call is not caught by the null check
    // (C segfaults reading the vtable); the error names the caller, not a
    // method looked up through the bogus vtable
    let mut img = Image::new(16);
    let meta = img.meta_slot("demo", "Thing", "virt");
    let m = img.method(0, 0, &[&meta[..], &[LoadNull, CallVirtual, 0, 0, 1, ReturnVoid]].concat());
    let r = run("nullVirtual", img.main(0, &[&[Call][..], &u2(m), &[LoadI0, ReturnPop]].concat()));
    assert_eq!(
        r.body(),
        "ERROR: Invalid memory access at 0x00000000\n  method: demo::Thing.virt\n  opcode: CallVirtual\n  stack:\n    demo::Thing.virt\n    unknown\nCannot run VM (103)\n"
    );
    assert_eq!(r.exit, ERR_INVALID_MEMORY_ACCESS);

    // a native handed a bad buffer
    let r = run("wildNative", main_image(&[&[LoadI0, LoadI1, LoadI0, LoadI4][..], &[CallNativeVoid, 0, 17, 4], &[LoadI0, ReturnPop]].concat()));
    assert_eq!(
        r.body(),
        "ERROR: Invalid memory access at 0x00000001\n  method: unknown\n  opcode: CallNativeVoid\n  stack:\n    unknown\nCannot run VM (103)\n"
    );

    // yield: sleep for yieldNs (which nothing sets on unix), then resume
    let r = run("yield", special_image(ERR_YIELD));
    assert_eq!(
        r.body(),
        "Simulate yield 0 \nVM Completed\nTotal Time       = <n> ms\nAssert Successes = 0\nAssert Failures  = 0\n\n--\n-- All svm tests passed\n--\n"
    );
    assert_eq!(r.exit, 0);

    // CallNativeVoid of a missing native: the C VM jumps through a NULL
    // function pointer, the port reports it like CallNative does
    let r = run("missingNativeVoid", main_image(&[CallNativeVoid, 4, 1, 0, LoadI0, ReturnPop]));
    assert_eq!(r.body(), "ERROR: missing  native method 4::1\nCannot run VM (12)\n");
    assert_eq!(r.exit, ERR_MISSING_NATIVE);

    std::fs::remove_dir_all(&dir).unwrap();
}
