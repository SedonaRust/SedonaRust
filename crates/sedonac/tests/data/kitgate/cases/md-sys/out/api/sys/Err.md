[![Sedona](../../logo.png)](/)
# Err
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > Err

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  sys::Err
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>Err</b>  </code>

Errors codes are assigned as follows:

```
  Non-recoverable:
    [C code: 1-39]
    [Sedona: 40-99]
    - don't attempt to auto-restart application because 
      the vm, scode, or app itself is invalid
```

```
  Recoverable: 
    [C code: 100-139]
    [Sedona: 140-249]
    - something went wrong at runtime, but if we auto-restart 
      the app things will probably start working again (at 
      least for a little while)
```

```
  Special: 
    [250-255]
    - special codes shared b/w C and Sedona code
```

---
## Fields
<dl>
### badPlatformService
<code>_public_ _static_ _const_ _define_ **int badPlatformService**</code>
### cannotInitApp
<code>_public_ _static_ _const_ _define_ **int cannotInitApp**</code>
### cannotInsert
<code>_public_ _static_ _const_ _define_ **int cannotInsert**</code>
### cannotLoadLink
<code>_public_ _static_ _const_ _define_ **int cannotLoadLink**</code>
### cannotMalloc
<code>_public_ _static_ _const_ _define_ **int cannotMalloc**</code>
### cannotOpenFile
<code>_public_ _static_ _const_ _define_ **int cannotOpenFile**</code>
### hibernate
<code>_public_ _static_ _const_ _define_ **int hibernate**</code>
### invalidAppEndMarker
<code>_public_ _static_ _const_ _define_ **int invalidAppEndMarker**</code>
### invalidArgs
<code>_public_ _static_ _const_ _define_ **int invalidArgs**</code>
### invalidCompEndMarker
<code>_public_ _static_ _const_ _define_ **int invalidCompEndMarker**</code>
### invalidKitId
<code>_public_ _static_ _const_ _define_ **int invalidKitId**</code>
### invalidMagic
<code>_public_ _static_ _const_ _define_ **int invalidMagic**</code>
### invalidSchema
<code>_public_ _static_ _const_ _define_ **int invalidSchema**</code>
### invalidTypeId
<code>_public_ _static_ _const_ _define_ **int invalidTypeId**</code>
### invalidVersion
<code>_public_ _static_ _const_ _define_ **int invalidVersion**</code>
### nameTooLong
<code>_public_ _static_ _const_ _define_ **int nameTooLong**</code>
### noPlatformService
<code>_public_ _static_ _const_ _define_ **int noPlatformService**</code>
### restart
<code>_public_ _static_ _const_ _define_ **int restart**</code>
### unexpectedEOF
<code>_public_ _static_ _const_ _define_ **int unexpectedEOF**</code>
### yield
<code>_public_ _static_ _const_ _define_ **int yield**</code>
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > Err
