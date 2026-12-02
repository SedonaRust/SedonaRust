[![Sedona](../../logo.png)](/)
# Freq
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Freq

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::Freq
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>Freq</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/control.png&#x22;]</code>


Freq calculates instantaneous input pulse frequency (based on rising edges).
Result is output in pulses per second and pulses per minute.

Note: since input is checked only once per app cycle, result cannot exceed 

```
      1/2 execute scan frequency.
```

---
## Fields
<dl>
### in
<code>_public_ _property_ **bool in**</code>

input
### ppm
<code>_public_ _property_ **float ppm** [unit=&#x22;per_minute&#x22;, readonly, precision=3]</code>

frequency in pulse per minute
### pps
<code>_public_ _property_ **float pps** [unit=&#x22;per_second&#x22;, readonly, precision=3]</code>

frequency in pulses per second

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
### start
<code>_public_ _virtual_ _override_ **void start()**</code>

Callback when component is first started in an app.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Freq
