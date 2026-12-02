[![Sedona](../../logo.png)](/)
# Link
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > Link

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  sys::Link
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>Link</b>  </code>

Link models an execution relationship between a source
component's slot to a target component's slot.

---
## Fields
<dl>
### fromComp
<code>_public_ **short fromComp**</code>
### fromSlot
<code>_public_ **byte fromSlot**</code>
### nextFrom
<code>_public_ **[Link](/api/sys/Link) nextFrom**</code>
### nextTo
<code>_public_ **[Link](/api/sys/Link) nextTo**</code>
### toComp
<code>_public_ **short toComp**</code>
### toSlot
<code>_public_ **byte toSlot**</code>

---
## Methods
### load
<code>_public_ **bool load([InStream](/api/sys/InStream) in, int fromComp)**</code>

Load the link from a binary format input stream.
Return true on success, false on error.
### propagate
<code>_public_ **void propagate()**</code>

Propage the link
### save
<code>_public_ **void save([OutStream](/api/sys/OutStream) out)**</code>

Save the link in binary format to the output stream.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > Link
