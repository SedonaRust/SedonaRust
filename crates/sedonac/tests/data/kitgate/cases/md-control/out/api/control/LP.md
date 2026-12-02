[![Sedona](../../logo.png)](/)
# LP
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > LP

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::LP
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>LP</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/numericPoint.png&#x22;]</code>


Pid Loop object

---
## Fields
<dl>
### bias
<code>_public_ _property_ **float bias** [config, precision=6]</code>

bias is applied directly to output if ki equals 0
### cv
<code>_public_ _property_ **float cv** [precision=3]</code>

process feedback
### direct
<code>_public_ _property_ **bool direct** [config]</code>

direct acting or reverse acting process
### enable
<code>_public_ _property_ **bool enable** [config]</code>

loop enable.  If false, output is held constant at previous value
### exTime
<code>_public_ _property_ **int exTime** [unit=&#x22;millisecond&#x22;, min=0, config]</code>

loop is executed every exTime ms
### kd
<code>_public_ _property_ **float kd** [unit=&#x22;second&#x22;, min=0.0, config, precision=6]</code>

derivative constant
### ki
<code>_public_ _property_ **float ki** [unit=&#x22;per_minute&#x22;, min=0.0, config, precision=6]</code>

integral constant
### kp
<code>_public_ _property_ **float kp** [min=0.0, config, precision=6]</code>

proportional constant
### max
<code>_public_ _property_ **float max** [config, precision=6]</code>

max out value
### maxDelta
<code>_public_ _property_ **float maxDelta** [min=0.0, config, precision=6]</code>

the max amount out is allowed to change in exTime ms
A setting of 0 disables this function
### min
<code>_public_ _property_ **float min** [config, precision=6]</code>

min out value
### out
<code>_public_ _property_ **float out** [readonly]</code>

out value, constrained to be between min and max
### sp
<code>_public_ _property_ **float sp** [summary, config]</code>

setpoint

---
## Methods
### changed
<code>_public_ _virtual_ _override_ **void changed([Slot](/api/sys/Slot) slot)**</code>

Behavior to execute when a property is changed externally
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
### start
<code>_public_ _virtual_ _override_ **void start()**</code>

Callback when component is first started in an app.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > LP
