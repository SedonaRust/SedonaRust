[![Sedona](../../logo.png)](/)
# AvgN
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > AvgN

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::AvgN
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>AvgN</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/math/average.png&#x22;]</code>


Modified Moving Average math object

```
  out = [(n-1)*out + in]/n = (total + in - avg)/n
```

```
  where total = approx. running total of last n samples
        avg   = last computed average = total/n 
```

```
  Note: 1) the "avg" value is "seeded" with the "in" 
           value at startup or whenever "n" changes
        2) the "total" value is "seeded" with (in * n)
           at startup or whenever "n" changes
        3) boolean input "reset" resets the object to 
           return to first execute cycle state, and avg
           and total are re "seeded".  This may be useful
           to invoke in an application where large step changes
           of "in" are expected and "n" is a high value, to prevent
           output lag of the input.
           
```

```
  For large step changes in values, the "out" value will asymptotically
  approach the "in" value.
```

---
## Fields
<dl>
### in
<code>_public_ _property_ **float in**</code>

value of in is added to average computation every execute cycle
### numSamplesToAvg
<code>_public_ _property_ **int numSamplesToAvg** [min=1, config]</code>

number of samples to average. One new sample is read every execute cycle.
### out
<code>_public_ _property_ **float out** [readonly]</code>

the average value updated every execute cycle
### reset
<code>_public_ _property_ **bool reset** [readonly]</code>

reset is invoked to re-initialize the averaging

---
## Methods
### changed
<code>_public_ _virtual_ _override_ **void changed([Slot](/api/sys/Slot) slot)**</code>

Behavior to execute when a property is changed externally
### computeAverage
<code>_public_ **void computeAverage()**</code>

average in a new sample
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
### start
<code>_public_ _virtual_ _override_ **void start()**</code>

Callback when component is first started in an app,
before the first call to propagateLinksTo() or execute().
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > AvgN
