[![Sedona](../../logo.png)](/)
# Sub2
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Sub2

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::Sub2
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>Sub2</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/math/subtract.png&#x22;]</code>


Sub2 Two Input Subtract object

out = in1 - in2

---
## Fields
<dl>
### in1
<code>_public_ _property_ **float in1**</code>

in1
### in2
<code>_public_ _property_ **float in2**</code>

in2
### out
<code>_public_ _property_ **float out** [readonly]</code>

result o subracting in1 - in2

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Sub2
