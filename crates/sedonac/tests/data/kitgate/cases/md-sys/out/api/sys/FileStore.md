[![Sedona](../../logo.png)](/)
# FileStore
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > FileStore

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    sys::FileStore
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>FileStore</b>  </code>

FileStore is used to implement the backing storage of File based I/O.  
Typically each storage device such as static RAM or EEPROM implements 
a subclass of FileStore and declares a singleton instance, inserting 
it into the FileStore static linked list at runtime.  Filenames are 
mapped to a FileStore instance via 'FileStore.lookup', which steps 
through the static linked list and calls accept() on each one, returning 
the first instance that returns true.

---
## Fields
<dl>
### next
<code>_public_ **[FileStore](/api/sys/FileStore) next**</code>

Pointer to next FileStore object in linked list.
### sys
<code>_public_ _static_ _inline_ **[FileStore](/api/sys/FileStore) sys**</code>

Built-in system file storage implementation.

```
  Also head of linked list of other FileStores, if any
```

---
## Methods
### accept
<code>_public_ _virtual_ **bool accept([Str](/api/sys/Str) filename)**</code>

Parse the given filename, and return true if this is the appropriate
FileStore instance to handle it.  Default is to return false.
### close
<code>_public_ _virtual_ **bool close([File](/api/sys/File) f)**</code>

Implementation for 'File.close'.
### doClose
<code>_public_ _static_ _native_ **bool doClose([Obj](/api/sys/Obj) fp)**</code>
### doFlush
<code>_public_ _static_ _native_ **void doFlush([Obj](/api/sys/Obj) fp)**</code>
### doFsync
<code>_public_ _static_ _native_ **void doFsync([Obj](/api/sys/Obj) fp)**</code>
### doOpen
<code>_public_ _static_ _native_ **[Obj](/api/sys/Obj) doOpen([Str](/api/sys/Str) name, [Str](/api/sys/Str) mode)**</code>
### doRead
<code>_public_ _static_ _native_ **int doRead([Obj](/api/sys/Obj) fp)**</code>
### doReadBytes
<code>_public_ _static_ _native_ **int doReadBytes([Obj](/api/sys/Obj) fp, byte[] b, int off, int len)**</code>
### doSeek
<code>_public_ _static_ _native_ **bool doSeek([Obj](/api/sys/Obj) fp, int pos)**</code>
### doSize
<code>_public_ _static_ _native_ **int doSize([Str](/api/sys/Str) name)**</code>
### doTell
<code>_public_ _static_ _native_ **int doTell([Obj](/api/sys/Obj) fp)**</code>
### doWrite
<code>_public_ _static_ _native_ **bool doWrite([Obj](/api/sys/Obj) fp, int b)**</code>
### doWriteBytes
<code>_public_ _static_ _native_ **bool doWriteBytes([Obj](/api/sys/Obj) fp, byte[] b, int off, int len)**</code>
### flush
<code>_public_ _virtual_ **void flush([File](/api/sys/File) f)**</code>

Implementation for 'File.out.flush'.
### fsync
<code>_public_ _virtual_ **void fsync([File](/api/sys/File) f)**</code>

Implementation for 'File.out.fsync'.
### insert
<code>_public_ _static_ **bool insert([FileStore](/api/sys/FileStore) fsObj)**</code>

Insert fsObj at end of FileStore list.

This function should be called by the constructor of an instance 
of a FileStore subclass, to insert itself into the list.

Always returns true.
No protection against adding an instance multiple times.
### lookup
<code>_public_ _static_ **[FileStore](/api/sys/FileStore) lookup([Str](/api/sys/Str) filename)**</code>

Return first FileStore instance from list that returns true from accept().
Returns FileStore.sys if no instance returns true.
### open
<code>_public_ _virtual_ **bool open([File](/api/sys/File) f, [Str](/api/sys/Str) mode)**</code>

Implementation for 'File.open'.
### read
<code>_public_ _virtual_ **int read([File](/api/sys/File) f)**</code>

Implementation for 'File.in.read'.
### readBytes
<code>_public_ _virtual_ **int readBytes([File](/api/sys/File) f, byte[] b, int off, int len)**</code>

Implementation for 'File.in.readBytes'.
### remove
<code>_public_ _static_ _native_ **bool remove([Str](/api/sys/Str) filename)**</code>

Unlink/Delete a file. Return true on success, false on failure.
### rename
<code>_public_ _static_ _native_ **bool rename([Str](/api/sys/Str) from, [Str](/api/sys/Str) to)**</code>

Rename a file. Return true on success, false on failure.
### seek
<code>_public_ _virtual_ **bool seek([File](/api/sys/File) f, int pos)**</code>

Implementation for 'File.seek'.
### size
<code>_public_ _virtual_ **int size([File](/api/sys/File) f)**</code>

Implementation for 'File.size'.  
Must work without opening the file.
### tell
<code>_public_ _virtual_ **int tell([File](/api/sys/File) f)**</code>

Implementation for 'File.tell'.
### write
<code>_public_ _virtual_ **bool write([File](/api/sys/File) f, int b)**</code>

Implementation for 'File.out.write'.
### writeBytes
<code>_public_ _virtual_ **bool writeBytes([File](/api/sys/File) f, byte[] b, int off, int len)**</code>

Implementation for 'File.out.writeBytes'.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > FileStore
