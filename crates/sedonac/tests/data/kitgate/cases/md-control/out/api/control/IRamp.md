[![Sedona](../../logo.png)](/)
# IRamp
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > IRamp

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::IRamp
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>IRamp</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/util/sine.png&#x22;]</code>


Ramp

```
  Triangle wave between min & max
  Slope is "delta" per "secs" seconds
  'max' must be configured greater than 'min'
```

---
## Fields
<dl>
### delta
<code>_public_ _property_ **int delta** [min=1, config]</code>

delta is added or subtracted from out every "secs" seconds
### max
<code>_public_ _property_ **int max** [config]</code>

max out value of the ramp object.  Once max is reached, out will start ramping down
### min
<code>_public_ _property_ **int min** [config]</code>

min out value of the ramp object.  Once min is reached, out will start ramping up
### out
<code>_public_ _property_ **int out** [readonly]</code>
### secs
<code>_public_ _property_ **long secs** [unit=&#x22;second&#x22;, min=1, config]</code>

determines how often delta is added/subtracted from out

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
### start
<code>_public_ _virtual_ _override_ **void start()**</code>

Start initializes the output
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > IRamp
