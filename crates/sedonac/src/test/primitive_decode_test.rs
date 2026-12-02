//! Port of `sedonac.test.PrimitiveDecodeTest`.

use super::{Test, TestMethod};
use sedona::Value;

pub fn methods() -> Vec<TestMethod> {
    vec![("testByte", test_byte), ("testShort", test_short), ("testInt", test_int), ("testLong", test_long)]
}

/// `x.decodeString(s)`, the exception thrown out of the test method
fn decode(v: &Value, s: &str) -> Value {
    v.decode_string(s).unwrap_or_else(|e| std::panic::panic_any(e.to_java_string()))
}

/// The numeric value of an integer `Value` (`x.val`).
fn val(v: &Value) -> i64 {
    match v {
        Value::Byte(b) => *b as i64,
        Value::Short(s) => *s as i64,
        Value::Int(i) => *i as i64,
        Value::Long(l) => *l,
        _ => std::panic::panic_any("java.lang.ClassCastException".to_string()),
    }
}

pub fn test_byte(t: &mut Test) {
    let mut b = Value::byte(0).unwrap_or_else(|e| std::panic::panic_any(e.to_java_string()));

    b = decode(&b, "0");
    t.verify(val(&b) == 0);

    b = decode(&b, "0x10");
    t.verify(val(&b) == 0x10);

    b = decode(&b, "255");
    t.verify(val(&b) == 255);

    b = decode(&b, "0xff");
    t.verify(val(&b) == 0xff);

    // out of range
    t.verify(b.decode_string("-1").is_err());

    // out of range
    t.verify(b.decode_string("256").is_err());
}

pub fn test_short(t: &mut Test) {
    let mut s = Value::short(0).unwrap_or_else(|e| std::panic::panic_any(e.to_java_string()));

    s = decode(&s, "0");
    t.verify(val(&s) == 0);

    s = decode(&s, "1234");
    t.verify(val(&s) == 1234);

    s = decode(&s, "0xffff");
    t.verify(val(&s) == 0xffff);

    s = decode(&s, "0x1234");
    t.verify(val(&s) == 0x1234);

    // out of range
    t.verify(s.decode_string("-1").is_err());

    // out of range
    t.verify(s.decode_string("0x10000").is_err());
}

pub fn test_int(t: &mut Test) {
    let mut i = Value::int(0);

    i = decode(&i, "0");
    t.verify(val(&i) == 0);

    i = decode(&i, "0x10");
    t.verify(val(&i) == 0x10);

    i = decode(&i, "5678");
    t.verify(val(&i) == 5678);

    i = decode(&i, "0x7fffffff");
    t.verify(val(&i) == 0x7fffffff);

    // out of range
    t.verify(i.decode_string("0xfffffffff").is_err());

    // out of range
    t.verify(i.decode_string("0x100000000").is_err());
}

pub fn test_long(t: &mut Test) {
    let mut l = Value::Long(0);

    l = decode(&l, "0");
    t.verify(val(&l) == 0);

    l = decode(&l, "0x10");
    t.verify(val(&l) == 0x10);

    l = decode(&l, "255");
    t.verify(val(&l) == 255);

    l = decode(&l, "0x7fffffffffffffff");
    t.verify(val(&l) == 0x7fffffffffffffff);

    // out of range
    t.verify(l.decode_string("0xfffffffffffffffff").is_err());

    // out of range
    t.verify(l.decode_string("0x10000000000000000").is_err());
}
