[![Sedona](../../logo.png)](/)
# Tstat
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Tstat

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::Tstat
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>Tstat</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/util/switch.png&#x22;]</code>


Tstat Provides On/Off or Floating Thermostat control

```
  raise & lower outputs operate independently of isHeating mode.
    lower will be set to true if cv > (sp + diff/2) and will
          remain set until cv < (sp - diff/2).
    raise will be set to true if cv < (sp - diff/2) and will
          remain set until CV > (sp + diff/2).
```

```
  out will be set based on isHeating mode.
    if isHeating
       out = raise
    else
       out = lower
```

---
## Fields
<dl>
### cv
<code>_public_ _property_ **float cv**</code>

actual
### diff
<code>_public_ _property_ **float diff** [summary, config]</code>

deadband centered around sp
### isHeating
<code>_public_ _property_ **bool isHeating** [summary, config]</code>

set true to put into heating mode, false for cooling mode
### lower
<code>_public_ _property_ **bool lower** [readonly]</code>

need to lower
### out
<code>_public_ _property_ **bool out** [readonly]</code>

calls for cooling or heating as required by sp/cv/isheating
### raise
<code>_public_ _property_ **bool raise** [readonly]</code>

need to raise
### sp
<code>_public_ _property_ **float sp** [summary, config]</code>

the setpoint

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Tstat
