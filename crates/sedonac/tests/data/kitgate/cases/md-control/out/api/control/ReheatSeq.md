[![Sedona](../../logo.png)](/)
# ReheatSeq
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > ReheatSeq

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::ReheatSeq
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>ReheatSeq</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/util/step.png&#x22;]</code>


ReheatSeq will provide a linear sequence of up to 4 loads based on configurable thresholds

Sets an output true if the "in" value is greater than corresponding threshold,
and returns the ouput to false if the "in" value is less than threshold minus the hysteresis value.  

"dOn" is the count of outputs that are true (0 to 4)

If "enable" is false, all outputs are set to false regardless of in value.

---
## Fields
<dl>
### dOn
<code>_public_ _property_ **byte dOn** [readonly]</code>

number of outputs currently turned on
### enable
<code>_public_ _property_ **bool enable** [config]</code>

all outputs are false if enable == false
### hysteresis
<code>_public_ _property_ **float hysteresis** [config]</code>

hysteresis value - in < threshold - hysteresis is required to turn an output off
### in
<code>_public_ _property_ **float in**</code>

cv input
### out1
<code>_public_ _property_ **bool out1** [readonly]</code>

output 1
### out2
<code>_public_ _property_ **bool out2** [readonly]</code>

output 2
### out3
<code>_public_ _property_ **bool out3** [readonly]</code>

output 3
### out4
<code>_public_ _property_ **bool out4** [readonly]</code>

output 4
### threshold1
<code>_public_ _property_ **float threshold1** [config]</code>

threshold to turn out1 on
### threshold2
<code>_public_ _property_ **float threshold2** [config]</code>

threshold to turn out2 on
### threshold3
<code>_public_ _property_ **float threshold3** [config]</code>

threshold to turn out3 on
### threshold4
<code>_public_ _property_ **float threshold4** [config]</code>

threshold to turn out4 on

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > ReheatSeq
