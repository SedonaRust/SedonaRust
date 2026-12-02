[![Sedona](../../logo.png)](/)
# Sub4
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Sub4

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      [control::Sub2](/api/control/Sub2)
        control::Sub4
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>Sub4</b>  </code>

Sub4 Four Input Subtract object

out = in1 - in2 - in3 - in4
out, in1, and in2 are inherited from Sub2 class

---
## Fields
<dl>
### in3
<code>_public_ _property_ **float in3**</code>

in3
### in4
<code>_public_ _property_ **float in4**</code>

in4

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Sub4
