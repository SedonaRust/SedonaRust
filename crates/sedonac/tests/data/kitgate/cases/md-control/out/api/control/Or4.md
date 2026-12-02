[![Sedona](../../logo.png)](/)
# Or4
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Or4

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      [control::Or2](/api/control/Or2)
        control::Or4
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>Or4</b>  </code>

Or4 4 input OR logic object
null inputs ignored.  If all inputs null, output is null
out = in1 || in2 || in3 || in4
in1 and in2 are inherited from Or2 class

---
## Fields
<dl>
### in3
<code>_public_ _property_ **bool in3**</code>

input 3
### in4
<code>_public_ _property_ **bool in4**</code>

input 4

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Or4
