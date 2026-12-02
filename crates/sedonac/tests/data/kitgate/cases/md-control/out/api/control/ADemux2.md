[![Sedona](../../logo.png)](/)
# ADemux2
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > ADemux2

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::ADemux2
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>ADemux2</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/util/split.png&#x22;]</code>


ADemux2 object selects one of two outputs to receive the input value, depending
on the value of boolean switch input.  The value
of the other output remains unchanged.

If s1 is false, then out1 is updated with in, and out2 value remains constant at previous value
If s2 is true, then out2 is updated with in, and out1 value remains constant at previous value

---
## Fields
<dl>
### in
<code>_public_ _property_ **float in**</code>

value to get routed to out1 or out2
### out1
<code>_public_ _property_ **float out1** [readonly]</code>

output 1
### out2
<code>_public_ _property_ **float out2** [readonly]</code>

output 2
### s1
<code>_public_ _property_ **bool s1**</code>

s1 selects whether 'in' gets routed to 'out1' (if false) or 'out2' (if true)

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > ADemux2
