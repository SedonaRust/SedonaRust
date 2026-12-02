[![Sedona](../../logo.png)](/)
# FloatOffset
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > FloatOffset

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::FloatOffset
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>FloatOffset</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/math/add.png&#x22;]</code>


FloatOffset: adds an offset value to the input value  

```
   out = in + offset
```

---
## Fields
<dl>
### in
<code>_public_ _property_ **float in**</code>

input value
### offset
<code>_public_ _property_ **float offset** [config]</code>

constant value to add to the input to get output
### out
<code>_public_ _property_ **float out** [readonly]</code>

out = in + offset

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > FloatOffset
