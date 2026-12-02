[![Sedona](../../logo.png)](/)
# Type
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > Type

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  sys::Type
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public const  class <b style='font-weight:bolder'>Type</b>  </code>

Type models the meta-data of a Component including its
virtual method tables and slot definitions.

---
## Fields
<dl>
### base
<code>_public_ _const_ **[Type](/api/sys/Type) base**</code>

Reference to the base class type or null if Component itself.
### boolId
<code>_public_ _static_ _const_ _define_ **int boolId**</code>
### bufId
<code>_public_ _static_ _const_ _define_ **int bufId**</code>
### byteId
<code>_public_ _static_ _const_ _define_ **int byteId**</code>
### doubleId
<code>_public_ _static_ _const_ _define_ **int doubleId**</code>
### errorId
<code>_public_ _static_ _const_ _define_ **int errorId**</code>
### floatId
<code>_public_ _static_ _const_ _define_ **int floatId**</code>
### id
<code>_public_ _const_ **byte id**</code>

Unique id within this type's kit; index into kit.types.
### intId
<code>_public_ _static_ _const_ _define_ **int intId**</code>
### kit
<code>_public_ _const_ **[Kit](/api/sys/Kit) kit**</code>

Reference to the Kit which contains this type.
### longId
<code>_public_ _static_ _const_ _define_ **int longId**</code>
### maxPrimitiveId
<code>_public_ _static_ _const_ _define_ **int maxPrimitiveId**</code>
### name
<code>_public_ _const_ **[Str](/api/sys/Str) name**</code>

Simple name string of this type which unique within the kit.
### shortId
<code>_public_ _static_ _const_ _define_ **int shortId**</code>
### sizeof
<code>_public_ _const_ **short sizeof**</code>

Number of bytes in memory an instance of this type requires.
### slots
<code>_public_ _const_ _inline_ **[Slot](/api/sys/Slot)[] slots**</code>

The list of this type's reflective slots (properties
and actions) including inherited slots.
### slotsLen
<code>_public_ _const_ **byte slotsLen**</code>

The number of slots in the slots array.
### voidId
<code>_public_ _static_ _const_ _define_ **int voidId**</code>

---
## Methods
### findSlot
<code>_public_ **[Slot](/api/sys/Slot) findSlot([Str](/api/sys/Str) name)**</code>

Find a slot by its simple name within this Type or
return null if not found.
### is
<code>_public_ **bool is([Type](/api/sys/Type) t)**</code>

Return if this type is or extends from the specified type.
### isPrimitive
<code>_public_ **bool isPrimitive()**</code>

Return if this one of the primitive types.
### slot
<code>_public_ **[Slot](/api/sys/Slot) slot(int id)**</code>

Get the slot for the specified id or return null if out of range.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > Type
