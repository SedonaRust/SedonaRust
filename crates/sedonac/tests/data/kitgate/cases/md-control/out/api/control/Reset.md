[![Sedona](../../logo.png)](/)
# Reset
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Reset

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::Reset
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>Reset</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/math/reset.png&#x22;]</code>


Reset re-scales in value to out value object

This function performs a "reset" on the input value.

"Reset" is a HVAC term for scaling a number between two limits.  

When inMin < inA < inMax, the output value scales linearly 
between outMin and outMax.  

If inA < inMin, the value is capped at outMin.  

If inA > inMax, the value is capped at outMax.

To calculate out, the following equation is used:
<pre>

```
        (outMax-outMin)
  out = --------------- * (in - inMin) + outMin
         (inMax-inMin)  
```

</pre>

---
## Fields
<dl>
### in
<code>_public_ _property_ **float in**</code>

input
### inMax
<code>_public_ _property_ **float inMax** [config]</code>

scaling constant inMax
### inMin
<code>_public_ _property_ **float inMin** [config]</code>

scaling constant inMin
### out
<code>_public_ _property_ **float out** [readonly]</code>

re-scaled output
### outMax
<code>_public_ _property_ **float outMax** [config]</code>

scaling constant outMax
### outMin
<code>_public_ _property_ **float outMin** [config]</code>

scaling constant outMin

---
## Methods
### changed
<code>_public_ _override_ **void changed([Slot](/api/sys/Slot) slot)**</code>

Behavior to execute when a property is changed externally
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
### start
<code>_public_ _virtual_ _override_ **void start()**</code>

Callback when component is first started in an app.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Reset
