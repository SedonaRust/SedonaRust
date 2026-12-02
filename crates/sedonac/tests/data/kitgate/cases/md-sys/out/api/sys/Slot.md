[![Sedona](../../logo.png)](/)
# Slot
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > Slot

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  sys::Slot
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public const  class <b style='font-weight:bolder'>Slot</b>  </code>

Slot models a property or action slot which is
available to the runtime via the reflection APIs.

---
## Fields
<dl>
### ACTION
<code>_public_ _static_ _const_ _define_ **int ACTION**</code>

Flag to indicate property versus action
### AS_STR
<code>_public_ _static_ _const_ _define_ **int AS_STR**</code>

Flag to indicate if a Buf should be treated as a Str
### CONFIG
<code>_public_ _static_ _const_ _define_ **int CONFIG**</code>

Flag to indicate configuration property versus runtime property
### OPERATOR
<code>_public_ _static_ _const_ _define_ **int OPERATOR**</code>

Flag to indicate if slot is operator level - if not 
operator then a slot is consider admin level.
### flags
<code>_public_ _const_ **byte flags**</code>

Bitmask for flags
### id
<code>_public_ _const_ **byte id**</code>

Index of this slot in its type slot list
### name
<code>_public_ _const_ **[Str](/api/sys/Str) name**</code>

Unique name of this slot in its type
### type
<code>_public_ _const_ **[Type](/api/sys/Type) type**</code>

Type of the slot.  If the slot is a property this is the type
the property stores.  If the slot is an action this is the
argument type.

---
## Methods
### isAction
<code>_public_ **bool isAction()**</code>

Is this an action slot.
### isAsStr
<code>_public_ **bool isAsStr()**</code>

Is this a Buf property which should be treated as a Str.
### isConfig
<code>_public_ **bool isConfig()**</code>

Is this a config property.
### isOperator
<code>_public_ **bool isOperator()**</code>

Is true if an operator level slot, or false if admin level.
### isProp
<code>_public_ **bool isProp()**</code>

Is this a property slot.
### matchProp
<code>_public_ **bool matchProp(int filter)**</code>

Return if this slot is a property against the specified
filter:

```
   '*' = any property
   'c' = only config properties
   'r' = only runtime properties
   'C' = only operator level config properties
   'R' = only operator level runtime properties
```
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > Slot
