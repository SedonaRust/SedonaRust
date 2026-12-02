//! Port of `sedona.Component`, the abstract base class of `OfflineComponent` and
//! `SoxComponent`.
//!
//! The original class has two halves, which are separate things here:
//!
//! * the concrete half (the type and the slot values with their typed getters and
//!   setters) is the struct [`ComponentBase`], which an implementation embeds;
//! * the abstract half is the trait [`Component`]: `id()`, `name()`, `links()` plus access
//!   to the embedded base.  The slot accessors are provided methods of the trait, so
//!   `comp.get_int_named("x")` works on any component.
//!
//! The original's tree navigation (`getParent()`, `getChildren()`, `getChild(name)`) is
//! not part of the trait: how a component reaches its parent and children depends on how
//! the implementation owns its tree (an arena of ids, `Arc`s, ...), and a trait method
//! returning a borrowed parent would force one design on all of them.  Implementations
//! provide those themselves; [`path`] builds the path string from the chain of names.
//!
//! A slot value is an `Option<Value>`: `None` is the original's null (the "value" of an
//! action slot).  The typed getters cast in the original; here a value of another type (or
//! no value) is an `Err` with the corresponding `ClassCastException` /
//! `NullPointerException`.
//!
//! Java overloads by slot or by name are spelled `get(slot)` / `get_named(name)`,
//! `set_int(slot, x)` / `set_int_named(name, x)`, and so on.

use crate::buf::Buf;
use crate::constants::*;
use crate::link::Link;
use crate::schema::{Slot, Type};
use crate::util::{Exception, Result};
use crate::value::Value;
use std::sync::atomic::{AtomicBool, Ordering};

/// The null component id is 0xffff
pub const NULL_ID: i32 = 0xffff;

/// Sedona limits the number of children under one parent to 200
pub const MAX_CHILDREN: i32 = 200;

static TEST_MODE: AtomicBool = AtomicBool::new(false);

/// The original's static `Component.testMode`: set to true to disable error checking in
/// the setters.
pub fn set_test_mode(test_mode: bool) {
    TEST_MODE.store(test_mode, Ordering::Relaxed);
}

/// See [`set_test_mode`].
pub fn test_mode() -> bool {
    TEST_MODE.load(Ordering::Relaxed)
}

/// The state every component has: its type and one value per slot of the type.
#[derive(Debug, Clone)]
pub struct ComponentBase {
    /// The original's `type` field.
    pub type_: Type,
    slots: Vec<Option<Value>>,
}

fn null_pointer() -> Exception {
    Exception::bare("java.lang.NullPointerException")
}

impl ComponentBase {
    /// A component of the given type with every slot at its default value.
    pub fn new(type_: Type) -> ComponentBase {
        let slots = type_.slots().iter().map(|s| s.def().cloned()).collect();
        ComponentBase { type_, slots }
    }

    /// The slot values by slot id.
    pub fn values(&self) -> &[Option<Value>] {
        &self.slots
    }

    /// Convenience for `type.slot(name)`.
    pub fn slot(&self, name: &str) -> Option<Slot> {
        self.type_.slot_named(name)
    }

    /// Convenience for `type.slot(name, true)`.
    pub fn slot_checked(&self, name: &str) -> Result<Slot> {
        self.type_.slot_checked(name)
    }

    /// Get a property.
    pub fn get(&self, slot: &Slot) -> Option<&Value> {
        self.slots.get(slot.id as usize).and_then(|v| v.as_ref())
    }

    fn req(&self, slot: &Slot) -> Result<&Value> {
        self.get(slot).ok_or_else(null_pointer)
    }

    /// Get a bool property.
    pub fn get_bool(&self, slot: &Slot) -> Result<bool> {
        self.req(slot)?.as_bool()
    }

    /// Get an integer (byte, short, or int) property.
    pub fn get_int(&self, slot: &Slot) -> Result<i32> {
        let v = self.req(slot)?;
        match slot.type_id() {
            BYTE_ID => v.as_byte(),
            SHORT_ID => v.as_short(),
            _ => v.as_int(),
        }
    }

    /// Get a long property.
    pub fn get_long(&self, slot: &Slot) -> Result<i64> {
        self.req(slot)?.as_long()
    }

    /// Get a float property.
    pub fn get_float(&self, slot: &Slot) -> Result<f32> {
        self.req(slot)?.as_float()
    }

    /// Get a double property.
    pub fn get_double(&self, slot: &Slot) -> Result<f64> {
        self.req(slot)?.as_double()
    }

    /// Get a Buf property (`None` is the original's null).
    pub fn get_buf(&self, slot: &Slot) -> Result<Option<&Buf>> {
        self.get(slot).map(|v| v.as_buf()).transpose()
    }

    /// Get a Buf asStr property.
    pub fn get_str(&self, slot: &Slot) -> Result<&str> {
        self.req(slot)?.as_str()
    }

    /// Set a property.  Unless test mode is on, the value is checked with
    /// `Slot::assert_value` first.
    pub fn set(&mut self, slot: &Slot, value: Option<Value>) -> Result<()> {
        if !test_mode() {
            slot.assert_value(value.as_ref())?;
        }
        match self.slots.get_mut(slot.id as usize) {
            Some(v) => {
                *v = value;
                Ok(())
            }
            None => Err(Exception::new(
                "java.lang.ArrayIndexOutOfBoundsException",
                format!("Index {} out of bounds for length {}", slot.id, self.slots.len()),
            )),
        }
    }

    /// Set a bool property.
    pub fn set_bool(&mut self, slot: &Slot, x: bool) -> Result<()> {
        self.set(slot, Some(Value::bool(x)))
    }

    /// Set an integer (byte, short, or int) property.
    pub fn set_int(&mut self, slot: &Slot, x: i32) -> Result<()> {
        let v = match slot.type_id() {
            BYTE_ID => Value::byte(x)?,
            SHORT_ID => Value::short(x)?,
            _ => Value::Int(x),
        };
        self.set(slot, Some(v))
    }

    /// Set a long property.
    pub fn set_long(&mut self, slot: &Slot, x: i64) -> Result<()> {
        self.set(slot, Some(Value::Long(x)))
    }

    /// Set a float property.
    pub fn set_float(&mut self, slot: &Slot, x: f32) -> Result<()> {
        self.set(slot, Some(Value::float(x)))
    }

    /// Set a double property.
    pub fn set_double(&mut self, slot: &Slot, x: f64) -> Result<()> {
        self.set(slot, Some(Value::double(x)))
    }

    /// Set a Buf property.
    pub fn set_buf(&mut self, slot: &Slot, x: Buf) -> Result<()> {
        self.set(slot, Some(Value::Buf(x)))
    }

    /// Set a Buf asStr property.
    pub fn set_str(&mut self, slot: &Slot, x: &str) -> Result<()> {
        self.set(slot, Some(Value::str(x)))
    }
}

/// Component is the abstract base of OfflineComponent and SoxComponent.  See the module
/// documentation.
pub trait Component {
    /// The embedded type and slot values.
    fn base(&self) -> &ComponentBase;

    /// The embedded type and slot values.
    fn base_mut(&mut self) -> &mut ComponentBase;

    /// Get the id which identifies this component in its app.
    fn id(&self) -> i32;

    /// Get the component name which is unique with its parent.
    fn name(&self) -> String;

    /// Get the list of links into and out of this component.
    fn links(&self) -> Vec<Link>;

    /// The component's type.
    fn type_(&self) -> &Type {
        &self.base().type_
    }

    /// To string representation: `qname[id name]`.
    fn to_display_string(&self) -> String {
        format!("{}[{} {}]", self.base().type_.qname, self.id(), self.name())
    }

    /// Convenience for `type.slot(name)`.
    fn slot(&self, name: &str) -> Option<Slot> {
        self.base().slot(name)
    }

    /// Convenience for `type.slot(name, true)`.
    fn slot_checked(&self, name: &str) -> Result<Slot> {
        self.base().slot_checked(name)
    }

    ////// get by slot //////

    /// Get a property.
    fn get(&self, slot: &Slot) -> Option<&Value> {
        self.base().get(slot)
    }

    /// Get a bool property.
    fn get_bool(&self, slot: &Slot) -> Result<bool> {
        self.base().get_bool(slot)
    }

    /// Get an integer (byte, short, or int) property.
    fn get_int(&self, slot: &Slot) -> Result<i32> {
        self.base().get_int(slot)
    }

    /// Get a long property.
    fn get_long(&self, slot: &Slot) -> Result<i64> {
        self.base().get_long(slot)
    }

    /// Get a float property.
    fn get_float(&self, slot: &Slot) -> Result<f32> {
        self.base().get_float(slot)
    }

    /// Get a double property.
    fn get_double(&self, slot: &Slot) -> Result<f64> {
        self.base().get_double(slot)
    }

    /// Get a Buf property.
    fn get_buf(&self, slot: &Slot) -> Result<Option<&Buf>> {
        self.base().get_buf(slot)
    }

    /// Get a Buf asStr property.
    fn get_str(&self, slot: &Slot) -> Result<&str> {
        self.base().get_str(slot)
    }

    ////// get by name //////

    /// Get a property by name.
    fn get_named(&self, name: &str) -> Result<Option<&Value>> {
        Ok(self.base().get(&self.slot_checked(name)?))
    }

    /// Get a bool property by name.
    fn get_bool_named(&self, name: &str) -> Result<bool> {
        self.base().get_bool(&self.slot_checked(name)?)
    }

    /// Get an integer (byte, short, or int) property by name.
    fn get_int_named(&self, name: &str) -> Result<i32> {
        self.base().get_int(&self.slot_checked(name)?)
    }

    /// Get a long property by name.
    fn get_long_named(&self, name: &str) -> Result<i64> {
        self.base().get_long(&self.slot_checked(name)?)
    }

    /// Get a float property by name.
    fn get_float_named(&self, name: &str) -> Result<f32> {
        self.base().get_float(&self.slot_checked(name)?)
    }

    /// Get a double property by name.
    fn get_double_named(&self, name: &str) -> Result<f64> {
        self.base().get_double(&self.slot_checked(name)?)
    }

    /// Get a Buf property by name.
    fn get_buf_named(&self, name: &str) -> Result<Option<&Buf>> {
        self.base().get_buf(&self.slot_checked(name)?)
    }

    /// Get a Buf asStr property by name.
    fn get_str_named(&self, name: &str) -> Result<&str> {
        self.base().get_str(&self.slot_checked(name)?)
    }

    ////// set by slot //////

    /// Set a property.
    fn set(&mut self, slot: &Slot, value: Option<Value>) -> Result<()> {
        self.base_mut().set(slot, value)
    }

    /// Set a bool property.
    fn set_bool(&mut self, slot: &Slot, x: bool) -> Result<()> {
        self.base_mut().set_bool(slot, x)
    }

    /// Set an integer (byte, short, or int) property.
    fn set_int(&mut self, slot: &Slot, x: i32) -> Result<()> {
        self.base_mut().set_int(slot, x)
    }

    /// Set a long property.
    fn set_long(&mut self, slot: &Slot, x: i64) -> Result<()> {
        self.base_mut().set_long(slot, x)
    }

    /// Set a float property.
    fn set_float(&mut self, slot: &Slot, x: f32) -> Result<()> {
        self.base_mut().set_float(slot, x)
    }

    /// Set a double property.
    fn set_double(&mut self, slot: &Slot, x: f64) -> Result<()> {
        self.base_mut().set_double(slot, x)
    }

    /// Set a Buf property.
    fn set_buf(&mut self, slot: &Slot, x: Buf) -> Result<()> {
        self.base_mut().set_buf(slot, x)
    }

    /// Set a Buf asStr property.
    fn set_str(&mut self, slot: &Slot, x: &str) -> Result<()> {
        self.base_mut().set_str(slot, x)
    }

    ////// set by name //////

    /// Set a property by its string name.
    fn set_named(&mut self, name: &str, value: Option<Value>) -> Result<()> {
        let slot = self.slot_checked(name)?;
        self.base_mut().set(&slot, value)
    }

    /// Set a bool property by name.
    fn set_bool_named(&mut self, name: &str, x: bool) -> Result<()> {
        let slot = self.slot_checked(name)?;
        self.base_mut().set_bool(&slot, x)
    }

    /// Set an int (byte, short, or int) property by name.
    fn set_int_named(&mut self, name: &str, x: i32) -> Result<()> {
        let slot = self.slot_checked(name)?;
        self.base_mut().set_int(&slot, x)
    }

    /// Set a long property by name.
    fn set_long_named(&mut self, name: &str, x: i64) -> Result<()> {
        let slot = self.slot_checked(name)?;
        self.base_mut().set_long(&slot, x)
    }

    /// Set a float property by name.
    fn set_float_named(&mut self, name: &str, x: f32) -> Result<()> {
        let slot = self.slot_checked(name)?;
        self.base_mut().set_float(&slot, x)
    }

    /// Set a double property by name.
    fn set_double_named(&mut self, name: &str, x: f64) -> Result<()> {
        let slot = self.slot_checked(name)?;
        self.base_mut().set_double(&slot, x)
    }

    /// Set a Buf property by name.
    fn set_buf_named(&mut self, name: &str, x: Buf) -> Result<()> {
        let slot = self.slot_checked(name)?;
        self.base_mut().set_buf(&slot, x)
    }

    /// Set a Buf asStr property by name.
    fn set_str_named(&mut self, name: &str, x: &str) -> Result<()> {
        let slot = self.slot_checked(name)?;
        self.base_mut().set_str(&slot, x)
    }
}

/// The original's `Component.path()`: the path string as a series of names separated by a
/// forward slash.  `names` are the names from the component itself up to and including
/// the root; the root alone (one name) is `"/"`, and the root's own name never appears in
/// a path.
pub fn path<S: AsRef<str>>(names: &[S]) -> String {
    if names.len() <= 1 {
        return "/".to_string();
    }
    let mut s = String::new();
    for name in names[..names.len() - 1].iter().rev() {
        s.push('/');
        s.push_str(name.as_ref());
    }
    s
}

/// Check that the name is valid, if not then return an `IllegalArgumentException`.
pub fn assert_name(name: &str) -> Result<()> {
    match check_name(name) {
        None => Ok(()),
        Some(err) => Err(Exception::illegal_argument(format!("Invalid name \"{}\" ({})", name, err))),
    }
}

/// Currently names are restricted to ASCII alphanumerics and a total length of 7 (plus 1
/// char for null terminator).  Return error string if invalid, `None` if valid.
pub fn check_name(name: &str) -> Option<&'static str> {
    let units: Vec<u16> = name.encode_utf16().collect();
    if units.len() > 7 {
        return Some("nameTooLong");
    }
    if units.is_empty() {
        return Some("nameEmpty");
    }
    for (i, &c) in units.iter().enumerate() {
        let c = c as u32;
        if ('A' as u32..='Z' as u32).contains(&c) {
            continue;
        }
        if ('a' as u32..='z' as u32).contains(&c) {
            continue;
        }
        if i == 0 {
            return Some("invalidFirstChar");
        }
        if ('0' as u32..='9' as u32).contains(&c) {
            continue;
        }
        if c == '_' as u32 {
            continue;
        }
        return Some("invalidChar");
    }
    None
}
