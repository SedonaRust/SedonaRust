[![Sedona](../../logo.png)](/)
# MemoryFile
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > MemoryFile

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  sys::MemoryFile
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public final  class <b style='font-weight:bolder'>MemoryFile</b>  </code>
---
## Fields
<dl>
### file
<code>_public_ **[File](/api/sys/File) file**</code>

reference to containing File instance
### mem
<code>_public_ **byte[] mem**</code>

the contents of the memory file. Modify at your peril.
### mode
<code>_public_ **byte mode**</code>

'r', 'w', 'm' or 0 if an error
### pos
<code>_public_ **int pos**</code>

current read/write position in the memory file.
### size
<code>_public_ **int size**</code>

size of the memory file. Less than zero indicates an error.
Modify at your peril.

---
## Methods
### eof
<code>_public_ **bool eof()**</code>

returns true if the position is past the end of file.
### writable
<code>_public_ **bool writable()**</code>

returns true if the memory file was opened for writing.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > MemoryFile
