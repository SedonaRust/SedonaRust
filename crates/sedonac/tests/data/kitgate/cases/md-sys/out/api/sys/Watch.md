[![Sedona](../../logo.png)](/)
# Watch
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > Watch

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    sys::Watch
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public abstract  class <b style='font-weight:bolder'>Watch</b>  </code>

Watch is used to manage an event queue of component changes.
Every component is allocated a byte per potential watch determined
by the Watch.max define.  To use the watch framework:

```
  - Create your own subclass of Watch
  - In your service create an array of your Watch subclass
  - Call App.initWatches() on service startup with your subclass array
  - To allocate a watch call App.openWatch() passing in the
    array of your subclasses
  - When you close a watch, make sure you call App.closeWatch()
```

---
## Fields
<dl>
### closed
<code>_public_ **bool closed**</code>

Is this watch open or closed
### eventAll
<code>_public_ _static_ _const_ _define_ **int eventAll**</code>

Watch bitmask for all change event bits
### eventConfig
<code>_public_ _static_ _const_ _define_ **int eventConfig**</code>

Watch bitmask indicating a pending config property change event
### eventLinks
<code>_public_ _static_ _const_ _define_ **int eventLinks**</code>

Watch bitmask indicating a pending link change event
### eventRuntime
<code>_public_ _static_ _const_ _define_ **int eventRuntime**</code>

Watch bitmask indicating a pending runtime property change event
### eventTree
<code>_public_ _static_ _const_ _define_ **int eventTree**</code>

Watch bitmask indicating a pending tree change event
### index
<code>_public_ **byte index**</code>

Bottom byte of the id is the index into App.watches
### max
<code>_public_ _static_ _const_ _define_ **int max**</code>

Number of concurrent watches to support
### rand
<code>_public_ **byte rand**</code>

The top byte of the id is randomized to prevent id collisions
### subAll
<code>_public_ _static_ _const_ _define_ **int subAll**</code>

Watch bitmask for all subscription bits
### subConfig
<code>_public_ _static_ _const_ _define_ **int subConfig**</code>

Watch bitmask indicating a subscription to config property changes
### subLinks
<code>_public_ _static_ _const_ _define_ **int subLinks**</code>

Watch bitmask indicating a subscription to link changes
### subRuntime
<code>_public_ _static_ _const_ _define_ **int subRuntime**</code>

Watch bitmask indicating a subscription to runtime property changes
### subTree
<code>_public_ _static_ _const_ _define_ **int subTree**</code>

Watch bitmask indicating a subscription to tree changes

---
## Methods
### fromSubBit
<code>_public_ _static_ **int fromSubBit(int subBit)**</code>

Map a subscription bit to its ASCII code.
### id
<code>_public_ **int id()**</code>

The watch id is a combination of the count in the
high byte and the index in the low byte.
### toEventBit
<code>_public_ _static_ **int toEventBit(int what)**</code>

Map ASCII codes to event bit:

```
 't' = eventTree
 'c' = eventConfig
 'r' = eventRuntime
 'l' = eventLink
 '*' = eventAll
```
### toSubBit
<code>_public_ _static_ **int toSubBit(int what)**</code>

Map ASCII codes to subscription bit:

```
 't' = subTree
 'c' = subConfig
 'r' = subRuntime
 'l' = subLink
 '*' = subAll
```
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > Watch
