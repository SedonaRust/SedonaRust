[![Sedona](../../logo.png)](/)
# Add2
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Add2

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::Add2
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>Add2</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/math/add.png&#x22;]</code>


Add2 adds two float inputs and writes the results to a float output

out = in1 + in2

---
## Fields
<dl>
### in1
<code>_public_ _property_ **float in1**</code>

input 1
### in2
<code>_public_ _property_ **float in2**</code>

input 2
### out
<code>_public_ _property_ **float out** [readonly]</code>

out is the sum of all inputs

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Add2
