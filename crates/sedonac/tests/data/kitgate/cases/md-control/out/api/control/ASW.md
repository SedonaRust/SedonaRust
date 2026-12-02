[![Sedona](../../logo.png)](/)
# ASW
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > ASW

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::ASW
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>ASW</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/util/switch.png&#x22;]</code>


ASW Analog Switch object switches one of two inputs to the output

out = s1 ? in2 : in1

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

output
### s1
<code>_public_ _property_ **bool s1**</code>

s1 switches in1 or in2 to out

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > ASW
