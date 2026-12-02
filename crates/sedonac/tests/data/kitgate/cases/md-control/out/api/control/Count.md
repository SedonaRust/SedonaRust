[![Sedona](../../logo.png)](/)
# Count
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Count

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::Count
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>Count</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/util/step.png&#x22;]</code>


pulse counter object, counts transitions form 0 to 1 of input "in"
Counts up if dir == true, counts down if dir == false
Forced to preset value if enable = false
In the case where dir == false, the counter will stop counting down at 0

---
## Fields
<dl>
### dir
<code>_public_ _property_ **bool dir** [falseText=&#x22;down&#x22;, defaultOnClone, config, trueText=&#x22;up&#x22;]</code>

Configures direction.  True = "up", False = "down"
### enable
<code>_public_ _property_ **bool enable**</code>

enable input
### in
<code>_public_ _property_ **bool in**</code>

input, transitions from false to true increment out by 1
### out
<code>_public_ _property_ **int out** [readonly]</code>

Number of times "in" property has transitioned from 0 to 1
### preset
<code>_public_ _property_ **int preset** [min=0, defaultOnClone, config]</code>

Presets the counter to a specific value, defaults to 0
### r
<code>_public_ _property_ **bool r**</code>

if r is true, out = preset and no counting takes place

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
increment/decrement the count on rising edge of "in" if "enable" is true
### reset
<code>_public_ _action_ **void reset()**</code>

Resets the counter to the "preset" value
### start
<code>_public_ _virtual_ _override_ **void start()**</code>

Override of start method to initialize the counter
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Count
