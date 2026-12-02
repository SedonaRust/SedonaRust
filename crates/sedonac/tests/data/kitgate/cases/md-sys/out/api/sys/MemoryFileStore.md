[![Sedona](../../logo.png)](/)
# MemoryFileStore
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > MemoryFileStore

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::FileStore](/api/sys/FileStore)
      sys::MemoryFileStore
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public abstract  class <b style='font-weight:bolder'>MemoryFileStore</b>  </code>

A file store implementation where the file contents are backed by an in-
memory byte[]. The memory file is modeled by a MemoryFile object. When a
sys::File is opened by this file store, the "fp" field of the File will be
assigned to a MemoryFile. Therefore, any open memory file can be accessed
by casting the fp field of the sys::File to a MemoryFile.

Sub-classes must implement the following abstract methods:

```
   int getMemorySize(File f)
   bool openMemoryFile(MemoryFile m)
```

---
## Fields
<dl>

---
## Methods
### close
<code>_public_ _override_ **bool close([File](/api/sys/File) f)**</code>
### flush
<code>_public_ _virtual_ _override_ **void flush([File](/api/sys/File) f)**</code>
### getMemorySize
<code>_public_ _abstract_ **int getMemorySize([File](/api/sys/File) f)**</code>

Return the size of the memory buffer back the file represented by "f".
### open
<code>_public_ _override_ **bool open([File](/api/sys/File) f, [Str](/api/sys/Str) mode)**</code>
### openMemoryFile
<code>_public_ _abstract_ **bool openMemoryFile([MemoryFile](/api/sys/MemoryFile) m)**</code>

Given a MemoryFile, the implementation must set the mem byte[] to point
to the contents being backed by the memory file.

Pre-Condition: all fields of the MemoryFile are initialized except for
the mem field.

return true on success, false on error.
### read
<code>_public_ _virtual_ _override_ **int read([File](/api/sys/File) f)**</code>
### readBytes
<code>_public_ _virtual_ _override_ **int readBytes([File](/api/sys/File) f, byte[] b, int off, int len)**</code>
### seek
<code>_public_ _virtual_ _override_ **bool seek([File](/api/sys/File) f, int pos)**</code>
### size
<code>_public_ _override_ **int size([File](/api/sys/File) f)**</code>

Must be implemented by getMemorySize(File f)
### tell
<code>_public_ _virtual_ _override_ **int tell([File](/api/sys/File) f)**</code>
### write
<code>_public_ _virtual_ _override_ **bool write([File](/api/sys/File) f, int b)**</code>
### writeBytes
<code>_public_ _virtual_ _override_ **bool writeBytes([File](/api/sys/File) f, byte[] b, int off, int len)**</code>
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > MemoryFileStore
