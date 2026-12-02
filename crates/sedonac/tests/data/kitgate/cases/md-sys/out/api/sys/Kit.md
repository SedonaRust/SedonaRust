[![Sedona](../../logo.png)](/)
# Kit
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > Kit

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  sys::Kit
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public const  class <b style='font-weight:bolder'>Kit</b>  </code>

Kit is a top unit of modularity in a Sedona
environment and serves as the container for Types.

---
## Fields
<dl>
### checksum
<code>_public_ _const_ **int checksum**</code>

Checksum of this kit.
### id
<code>_public_ _const_ **byte id**</code>

Unique id for kit within a given environment; index into Sys.kits
### name
<code>_public_ _const_ **[Str](/api/sys/Str) name**</code>

Name string of this kit.
### types
<code>_public_ _const_ _inline_ **[Type](/api/sys/Type)[] types**</code>

List of types this kit contains, bounded by typesLen.
### typesLen
<code>_public_ _const_ **byte typesLen**</code>

Length of the types array.
### version
<code>_public_ _const_ **[Str](/api/sys/Str) version**</code>

Version of this kit.

---
## Methods
### findType
<code>_public_ **[Type](/api/sys/Type) findType([Str](/api/sys/Str) name)**</code>

Find a type by its simple name unique to this
kit or return null if not found.
### type
<code>_public_ **[Type](/api/sys/Type) type(int id)**</code>

Get the type for the specified id or return null if out of range.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > Kit
