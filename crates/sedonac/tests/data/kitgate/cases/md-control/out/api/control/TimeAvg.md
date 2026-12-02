[![Sedona](../../logo.png)](/)
# TimeAvg
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > TimeAvg

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::TimeAvg
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>TimeAvg</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/math/average.png&#x22;]</code>


TimeAvg object averages "in" over the configured time.

Note that this is NOT a running or moving average - this object caches the average over
the previous time as the out value, and updates out every "time" ms.

Until the first full cycle has elapsed, out is set to average of all samples so far.

The average may be reset/restarted at any time using the "reset" action.

---
## Fields
<dl>
### in
<code>_public_ _property_ **float in**</code>

The value to average
### out
<code>_public_ _property_ **float out** [readonly]</code>

Value averaged over last "time" period
### time
<code>_public_ _property_ **int time** [summary, unit=&#x22;millisecond&#x22;, config]</code>

The time period over which to average the in value to get the out value

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

calculate the average.  If not enough samples collected, then average the ones we have.
### reset
<code>_public_ _action_ **void reset()**</code>

Reset the average computation
### start
<code>_public_ _virtual_ _override_ **void start()**</code>

Override start to initialize averaging variables
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > TimeAvg
