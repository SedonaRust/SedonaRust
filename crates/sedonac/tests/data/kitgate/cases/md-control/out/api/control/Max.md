[![Sedona](../../logo.png)](/)
# Max
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Max

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::Max
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>Max</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/control.png&#x22;]</code>


Max selects the highest of 2 inputs to send to the output

---
## Fields
<dl>
### in1
<code>_public_ _property_ **float in1**</code>

first value for comparison
### in2
<code>_public_ _property_ **float in2**</code>

second value for comparison
### out
<code>_public_ _property_ **float out** [readonly]</code>

the minimum of in1 and in2

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute the comparison
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Max
