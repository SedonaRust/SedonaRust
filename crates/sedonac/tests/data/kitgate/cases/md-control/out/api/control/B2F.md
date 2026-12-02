[![Sedona](../../logo.png)](/)
# B2F
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > B2F

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::B2F
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>B2F</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/util/switch.png&#x22;]</code>


B2F 16 bit binary to float encoder object

out   = encoded value of inputs, with in16 the MSB and in1 as the LSB.
count = sum of the inputs that are active.

---
## Fields
<dl>
### count
<code>_public_ _property_ **float count** [readonly]</code>

count = sum of the inputs that are active.
### in1
<code>_public_ _property_ **bool in1**</code>

in1
### in10
<code>_public_ _property_ **bool in10**</code>

in10
### in11
<code>_public_ _property_ **bool in11**</code>

in11
### in12
<code>_public_ _property_ **bool in12**</code>

in12
### in13
<code>_public_ _property_ **bool in13**</code>

in13
### in14
<code>_public_ _property_ **bool in14**</code>

in14
### in15
<code>_public_ _property_ **bool in15**</code>

in15
### in16
<code>_public_ _property_ **bool in16**</code>

in16
### in2
<code>_public_ _property_ **bool in2**</code>

in2
### in3
<code>_public_ _property_ **bool in3**</code>

in3
### in4
<code>_public_ _property_ **bool in4**</code>

in4
### in5
<code>_public_ _property_ **bool in5**</code>

in5
### in6
<code>_public_ _property_ **bool in6**</code>

in6
### in7
<code>_public_ _property_ **bool in7**</code>

in7
### in8
<code>_public_ _property_ **bool in8**</code>

in8
### in9
<code>_public_ _property_ **bool in9**</code>

in9
### out
<code>_public_ _property_ **float out** [readonly]</code>

out = encoded value of inputs, with in16 the MSB and in1 as the LSB.

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > B2F
