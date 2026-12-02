[![Sedona](../../logo.png)](/)
# Round
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Round

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::Round
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>Round</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/numericPoint.png&#x22;]</code>


Rounds a float to nearest n places.  Uses the tie-breaker rule that positive number are
rounded up if a tie-break situation exists, and negative numbers are rounded down ("more negative")
if a tie-break situation exists.

Example:  123.456 with n = 0 : rounds to 123.000

```
                  with n = 1 : rounds to 123.500
                  with n = -1: rounds to 120.000
```

Example: -123.456 with n = 0 : rounds to -123.000

```
                  with n = 1 : rounds to -123.500
                  with n = -1: rounds to -120.000
```

```
 Positive numbers:
 1) multiply by 10^n
 2) add 0.5 and truncate (convert to integer)
 3) divide by 10^n
```

```
 Negative numbers:
 1) multiply by 10^n
 2) subtract 0.5 and truncate (convert to integer)
 3) divide by 10^n
```

```
  where n = number of decimal places to round
```

```
  out = round(in)
```

---
## Fields
<dl>
### decimalPlaces
<code>_public_ _property_ **int decimalPlaces** [min=-1, max=3, config]</code>

number of decimal places to round
### in
<code>_public_ _property_ **float in** [precision=3]</code>

input value
### out
<code>_public_ _property_ **float out** [readonly, precision=1]</code>

out = in rounded to a precision

---
## Methods
### changed
<code>_public_ _virtual_ _override_ **void changed([Slot](/api/sys/Slot) slot)**</code>

Component override of changed
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute
### start
<code>_public_ _virtual_ _override_ **void start()**</code>

Component override of start sets up a multiplier factor
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > Round
