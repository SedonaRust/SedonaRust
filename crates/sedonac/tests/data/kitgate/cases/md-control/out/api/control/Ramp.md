[![Sedona](../../logo.png)](/)
# Ramp
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Ramp

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::Ramp
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>Ramp</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/util/sine.png&#x22;]</code>


Ramp

```
  Triangle or sawtooth wave between min & max.
  New value calculated every execute cycle (does not rely on execution rate).
```

---
## Fields
<dl>
### SAWTOOTH
<code>_public_ _static_ _const_ _define_ **bool SAWTOOTH**</code>
### TRIANGLE
<code>_public_ _static_ _const_ _define_ **bool TRIANGLE**</code>
### max
<code>_public_ _property_ **float max** [config]</code>

Maximum value
### min
<code>_public_ _property_ **float min** [config]</code>

Minimum value
### out
<code>_public_ _property_ **float out** [readonly]</code>

Ramp output
### period
<code>_public_ _property_ **float period** [unit=&#x22;second&#x22;, min=0, config, precision=0]</code>

Ramp period
If rampType is true (triangle) then this is the time it 
takes to complete up/down cycle.
If rampType is false (sawtooth) then this is the time it 
takes to complete up cycle.
A value of 0 forces output to min value.
### periodInNanos
<code>_public_ **long periodInNanos**</code>
### rampType
<code>_public_ _property_ **bool rampType** [falseText=&#x22;sawtooth&#x22;, config, trueText=&#x22;triangle&#x22;]</code>

Specifies whether ramp is sawtooth (min to max and repeat), or
triangle (min to max/max to min and repeat)
Defaults to triangle.
### range
<code>_public_ **float range**</code>

---
## Methods
### changed
<code>_public_ _virtual_ _override_ **void changed([Slot](/api/sys/Slot) slot)**</code>

recompute internal constants if ramp parameters change
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
### start
<code>_public_ _virtual_ _override_ **void start()**</code>

compute internal constants at startup
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Ramp
