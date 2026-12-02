[![Sedona](../../logo.png)](/)
# Component
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > Component

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    sys::Component
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>Component</b>  </code>

Component is the base class for all Sedona component classes.

---
## Fields
<dl>
### ADDED
<code>_public_ _static_ _const_ _define_ **int ADDED**</code>
### REMOVED
<code>_public_ _static_ _const_ _define_ **int REMOVED**</code>
### REORDERED
<code>_public_ _static_ _const_ _define_ **int REORDERED**</code>
### children
<code>_public_ **short children**</code>

First child id in linked list of children (do not modify directly)
### id
<code>_public_ **short id**</code>

Identifier in application (do not modify directly)
### linksFrom
<code>_public_ **[Link](/api/sys/Link) linksFrom**</code>

Linked list of Links where this is the "from" component
### linksTo
<code>_public_ **[Link](/api/sys/Link) linksTo**</code>

Linked list of Links where this is the "to" component
### meta
<code>_public_ _property_ **int meta** [config]</code>

Metadata common to all components is packed into 32-bits:

```
  00-03: nibble for security groups
  16-23: byte logical x coordinate on wiresheet
  23-31: byte logical y coordinate on wiresheet
```
### name
<code>_public_ _inline_ **[Str](/api/sys/Str) name**</code>
### nameLen
<code>_public_ _static_ _const_ _define_ **int nameLen**</code>

Human name for this component which is unique
within its parent (do not modify directly)
### nextSibling
<code>_public_ **short nextSibling**</code>

Next sibling id for linked list of components under
a given parent (do not modify directly)
### nullId
<code>_public_ _static_ _const_ _define_ **int nullId**</code>

This value represents a null two byte id as 0xffff
### parent
<code>_public_ **short parent**</code>

Parent id or nullId if root App or unmounted (do not modify directly)
### type
<code>_public_ _const_ **[Type](/api/sys/Type) type**</code>

Reference to the Type instance which describes this Component.
### watchFlags
<code>_public_ _inline_ **byte[] watchFlags**</code>

Bitmask for each watch's subscriptions and events

---
## Methods
### allowChildExecute
<code>_public_ _virtual_ **bool allowChildExecute()**</code>

allowChildExecute returns false if child components of this
should not have execute() called this app cycle.
### changed
<code>_public_ _virtual_ **void changed([Slot](/api/sys/Slot) slot)**</code>

The changed method must be called when a slot is modified.
It is automatically called whenever setting a property
field with a primitive type (bool, byte, short, int, and
float).  However it must be manually called after updating
the contents of a Buf property.  If you override this
method, you MUST call super!
### childEvent
<code>_public_ _virtual_ **int childEvent(int eType, [Component](/api/sys/Component) child)**</code>

Called on parent when a child event occurs.  Only called if app is
running.

Defined event types are:

REMOVED - notification that child has been removed from component.  

```
  Should always return 0.  Called after stop() on child.
```

ADDED   - notification that child has been added to component.  

```
  Should always return 0.   Called prior to loaded() / start() on child.
```

REORDERED - notification that component's children have been reordered.  

```
  Should always return 0.   Called after the reordering is complete.
  Only called once per reorder event; child arg is always null.
```

Future event types may make use of return code.
### execute
<code>_public_ _virtual_ **void execute()**</code>

Execute is called once every scan using the
simple round-robin scan engine.
### fireLinksChanged
<code>_public_ **void fireLinksChanged()**</code>

Fire the links changed event on this component by marking
the link event bit for each watch's bitmask.
### fireTreeChanged
<code>_public_ **void fireTreeChanged()**</code>

Fire a tree changed event on this component by marking
the tree event bit for each watch's bitmask.
### getBool
<code>_public_ _native_ **bool getBool([Slot](/api/sys/Slot) slot)**</code>

Get a bool property using reflection.
### getBuf
<code>_public_ _native_ **[Buf](/api/sys/Buf) getBuf([Slot](/api/sys/Slot) slot)**</code>

Get a Buf property using reflection.
### getDouble
<code>_public_ _native_ **double getDouble([Slot](/api/sys/Slot) slot)**</code>

Get a double property using reflection.
### getFloat
<code>_public_ _native_ **float getFloat([Slot](/api/sys/Slot) slot)**</code>

Get a float property using reflection.
### getInt
<code>_public_ _native_ **int getInt([Slot](/api/sys/Slot) slot)**</code>

Get an integer (byte, short, or int) property using reflection.
### getLong
<code>_public_ _native_ **long getLong([Slot](/api/sys/Slot) slot)**</code>

Get a long property using reflection.
### invokeAction
<code>_public_ **void invokeAction([InStream](/api/sys/InStream) in, [Slot](/api/sys/Slot) slot)**</code>

Decode a value from the input stream
and invoke for the specified action.
### invokeBool
<code>_public_ _native_ **void invokeBool([Slot](/api/sys/Slot) slot, bool arg)**</code>

Invoke an action which takes a boolean argument.
### invokeBuf
<code>_public_ _native_ **void invokeBuf([Slot](/api/sys/Slot) slot, [Buf](/api/sys/Buf) arg)**</code>

Invoke an action which takes a Buf argument.
### invokeDouble
<code>_public_ _native_ **void invokeDouble([Slot](/api/sys/Slot) slot, double arg)**</code>

Invoke an action which takes a double argument.
### invokeFloat
<code>_public_ _native_ **void invokeFloat([Slot](/api/sys/Slot) slot, float arg)**</code>

Invoke an action which takes a float argument.
### invokeInt
<code>_public_ _native_ **void invokeInt([Slot](/api/sys/Slot) slot, int arg)**</code>

Invoke an action which takes an int argument.
### invokeLong
<code>_public_ _native_ **void invokeLong([Slot](/api/sys/Slot) slot, long arg)**</code>

Invoke an action which takes a long argument.
### invokeVoid
<code>_public_ _native_ **void invokeVoid([Slot](/api/sys/Slot) slot)**</code>

Invoke an action which takes no arguments.
### linkEvent
<code>_public_ _virtual_ **int linkEvent(int eType, [Link](/api/sys/Link) link)**</code>

Called on a component when a link event occurs.  Only called
if app is running.

Defined event types are:

REMOVED - link has been removed from the component.  

```
  Should always return 0
```

ADDED   - link has been added to the component.  

```
  Should always return 0. 
```

Future event types may make use of return code.
### loadAppComp
<code>_public_ **int loadAppComp([InStream](/api/sys/InStream) in)**</code>

Load the component's configuration from a binary
format input stream - see saveAppComp() for format.
We assume component id and type id have already been
read.  Return 0 on success or non-zero on error.
### loadProp
<code>_public_ **void loadProp([InStream](/api/sys/InStream) in, [Slot](/api/sys/Slot) slot)**</code>

Decode a value from the input stream
and set for the specified property.
### loadProps
<code>_public_ **void loadProps([InStream](/api/sys/InStream) in, int filter)**</code>

Load the property values to the output stream.
Filter:

```
  0   = all
  'c' = config only
  'r' = runtime only
```
### loaded
<code>_public_ _virtual_ **void loaded()**</code>

Callback when component is loaded into an app.  This occurs
before the start phase.  Only called if app is running.
### lookupByName
<code>_public_ **[Component](/api/sys/Component) lookupByName([Str](/api/sys/Str) name)**</code>

Lookup a child by name or return null.
### parentEvent
<code>_public_ _virtual_ **int parentEvent(int eType, [Component](/api/sys/Component) parent)**</code>

Called on a child when a parent event occurs.  Only called if app is
running.

Defined event types are:

REMOVED - notification that child has been removed/unparented.  

```
  Should always return 0.  Called after stop() on child.
```

ADDED   - notification this child has been parented.  

```
  Should always return 0.  Called prior to loaded() / start() on child.
```

Future event types may make use of return code.
### path
<code>_public_ **[Component](/api/sys/Component)[] path()**</code>

Get the path of this component from the root App.
The end of the path is denoted by null.  The list
is a shared static buffer.  Return null on error or
if not mounted under an Sys.app.
### saveAppComp
<code>_public_ **void saveAppComp([OutStream](/api/sys/OutStream) out)**</code>

Save the component's application information in
binary format to the output stream:

```
  appComp
  {
    u2      id
    u1      kitId
    u1      typeId
    str     name
    u2      parent
    u2      children
    u2      nextSibling
    val[]   configProps
    u1      ';' end marker
  }
```
### saveProp
<code>_public_ **void saveProp([OutStream](/api/sys/OutStream) out, [Slot](/api/sys/Slot) prop)**</code>

Save a property value to the output stream.
### saveProps
<code>_public_ **void saveProps([OutStream](/api/sys/OutStream) out, int filter)**</code>

Save the property values to the output stream.
Filter:

```
  0   = all
  'c' = config only
  'r' = runtime only
```
### setBool
<code>_public_ **void setBool([Slot](/api/sys/Slot) slot, bool val)**</code>

Set a bool property using reflection.
### setDouble
<code>_public_ **void setDouble([Slot](/api/sys/Slot) slot, double val)**</code>

Set a double property using reflection.
### setFloat
<code>_public_ **void setFloat([Slot](/api/sys/Slot) slot, float val)**</code>

Set a float property using reflection.
### setInt
<code>_public_ **void setInt([Slot](/api/sys/Slot) slot, int val)**</code>

Set an integer (byte, short, or int) property using reflection.
### setLong
<code>_public_ **void setLong([Slot](/api/sys/Slot) slot, long val)**</code>

Set a long property using reflection.
### setToDefault
<code>_public_ _virtual_ **void setToDefault([Slot](/api/sys/Slot) slot)**</code>

Set property to a default value.  
Called when a link is removed from an input slot.
### start
<code>_public_ _virtual_ **void start()**</code>

Callback when component is first started in an app.  This occurs
only after all components have had their loaded callback invoked. 
Only called if app is running
### stop
<code>_public_ _virtual_ **void stop()**</code>

Callback when component is first stopped in an app.  Only called
if app is running.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > Component
