[![Sedona](../../logo.png)](/)
# File
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > File

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  sys::File
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public final  class <b style='font-weight:bolder'>File</b>  </code>

File is used to manage I/O to a "file".  A Sedona VM may support
multiple file backing storage devices via FileStore subclasses.

---
## Fields
<dl>
### fp
<code>_public_ **[Obj](/api/sys/Obj) fp**</code>
### in
<code>_public_ _inline_ **[InStream](/api/sys/InStream) in**</code>
### name
<code>_public_ **[Str](/api/sys/Str) name**</code>
### out
<code>_public_ _inline_ **[OutStream](/api/sys/OutStream) out**</code>
### store
<code>_public_ **[FileStore](/api/sys/FileStore) store**</code>

---
## Methods
### File
<code>_public_ **void File()**</code>

File constructor.
### close
<code>_public_ **bool close()**</code>

Close this file.  Return true on success or false on failure.
### exists
<code>_public_ **bool exists()**</code>

Return if the file identified by name exists on the file system.
This method may used without opening the file.
### fsync
<code>_public_ **void fsync()**</code>

Flush libc buffers and sync all pending writes to persistent storage.
### open
<code>_public_ **bool open([Str](/api/sys/Str) mode)**</code>

Open the file using the configured name field.  Mode
is a string how IO will be performed:

```
  - "r": open for reading
  - "w": open for writing (truncate existing)
  - "m": open for modification and read/writing (don't truncate)
```

Return true on success or false on error.

Note although the mode strings are passed as simply "r", "w", or
"m", it is expected that files are always opened for binary
IO - for example "w" maps to the C fopen mode of "wb".
### seek
<code>_public_ **bool seek(int pos)**</code>

Seek to a specific byte offset position in the file.
Return true on success or false on failure.  A failure
typically indicates a seek past the file limit of the
device's "file system".  Use tell to read the current
position.
### size
<code>_public_ **int size()**</code>

Return the size in bytes of the file, or -1 if the file does
not exist or cannot currently be accessed (e.g. if open for
writing).  This method may used without opening the file.
### tell
<code>_public_ **int tell()**</code>

Return the current byte offset position of the file.  
Use seek to change the current position. Returns -1
on an error.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > File
