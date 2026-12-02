[![Sedona](../../logo.png)](/)
# LSeq
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > LSeq

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::LSeq
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>LSeq</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/util/step.png&#x22;]</code>


LSeq will provide a linear sequence of 1 to 16 loads.

Analogous to a bar graph of the input value, where the delta represented by each 
output is (inMax-inMin)/(numOuts + 1).  So given an input value, outputs 1
through n will be set true, and any remaining outputs will be false.

If 'in' > 'inMax', then 'numOuts' outputs will be set true, and 'ovfl' will be set true
The range of 'inMin' to 'inMax' is divided into 'numOuts+1' threshold
values (delta), where:

```
   'out1' is driven true if in > inMin + 1*delta,
   'out1' and 'out2' are driven true if in > inMin + 2*delta,
   'out1','out2', and 'out3' are driven true if in > inMin + 3*delta,
   etc
   delta = inMax-inMin/(numOuts + 1)
```

A hysteresis of 1/2 delta is required to turn an output off.

---
## Fields
<dl>
### dOn
<code>_public_ _property_ **byte dOn** [readonly]</code>

Number of outputs turned on
### delta
<code>_public_ _property_ **float delta** [readonly]</code>

Size of each output's range
delta = (inMax-inMin)/(numOuts+1)
### in
<code>_public_ _property_ **float in**</code>

input will be divided into 'numOuts' sub ranges over the range inMin to inMax
### inMax
<code>_public_ _property_ **float inMax** [config]</code>

Expected input maximum
### inMin
<code>_public_ _property_ **float inMin** [config]</code>

Expected input minimum
### invalidConfig
<code>_public_ **bool invalidConfig**</code>
### max
<code>_public_ **float max**</code>
### min
<code>_public_ **float min**</code>
### numOuts
<code>_public_ _property_ **int numOuts** [min=1, max=16, config]</code>

The range of 'inMin' to 'inMax' is divided into 'numOuts' threshold
values, where:

```
   delta = (inMax-inMin)/(numOuts + 1)
   'out1' is driven true if in > inMin + 1*delta,
   'out1' and 'out2' are driven true if in > inMin + 2*delta,
   'out1','out2', and 'out3' are driven true if in > inMin + 3*delta,
   etc
```
### out1
<code>_public_ _property_ **bool out1** [readonly]</code>

output 1
### out10
<code>_public_ _property_ **bool out10** [readonly]</code>

output 10
### out11
<code>_public_ _property_ **bool out11** [readonly]</code>

output 11
### out12
<code>_public_ _property_ **bool out12** [readonly]</code>

output 12
### out13
<code>_public_ _property_ **bool out13** [readonly]</code>

output 13
### out14
<code>_public_ _property_ **bool out14** [readonly]</code>

output 14
### out15
<code>_public_ _property_ **bool out15** [readonly]</code>

output 15
### out16
<code>_public_ _property_ **bool out16** [readonly]</code>

output 16
### out2
<code>_public_ _property_ **bool out2** [readonly]</code>

output 2
### out3
<code>_public_ _property_ **bool out3** [readonly]</code>

output 3
### out4
<code>_public_ _property_ **bool out4** [readonly]</code>

output 4
### out5
<code>_public_ _property_ **bool out5** [readonly]</code>

output 5
### out6
<code>_public_ _property_ **bool out6** [readonly]</code>

output 6
### out7
<code>_public_ _property_ **bool out7** [readonly]</code>

output 7
### out8
<code>_public_ _property_ **bool out8** [readonly]</code>

output 8
### out9
<code>_public_ _property_ **bool out9** [readonly]</code>

output 9
### ovfl
<code>_public_ _property_ **bool ovfl** [readonly]</code>

Overflow is set when in > inMax

---
## Methods
### changed
<code>_public_ _override_ **void changed([Slot](/api/sys/Slot) slot)**</code>

Behavior to execute when a property is changed externally
Update the delta value
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
### start
<code>_public_ _virtual_ _override_ **void start()**</code>

Callback when component is first started in an app.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > LSeq
