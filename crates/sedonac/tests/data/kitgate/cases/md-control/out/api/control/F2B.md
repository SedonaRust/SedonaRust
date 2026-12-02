[![Sedona](../../logo.png)](/)
# F2B
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > F2B

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      control::F2B
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>F2B</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/control/util/switch.png&#x22;]</code>


F2b float 16 bit decoder object
The input float is cast to an int, which is then decoded to 16 bools of output
out1 to out16 = decode with out1 = LSB and out16 = MSB
ovrf is set if in > 65535

---
## Fields
<dl>
### in
<code>_public_ _property_ **float in**</code>

input value to be decoded
### out1
<code>_public_ _property_ **bool out1** [readonly]</code>

out1 is set if bit 0 (LSB) is set
### out10
<code>_public_ _property_ **bool out10** [readonly]</code>

out2 is set if bit 9 is set
### out11
<code>_public_ _property_ **bool out11** [readonly]</code>

out2 is set if bit 10 is set
### out12
<code>_public_ _property_ **bool out12** [readonly]</code>

out2 is set if bit 11 is set
### out13
<code>_public_ _property_ **bool out13** [readonly]</code>

out2 is set if bit 12 is set
### out14
<code>_public_ _property_ **bool out14** [readonly]</code>

out2 is set if bit 13 is set
### out15
<code>_public_ _property_ **bool out15** [readonly]</code>

out2 is set if bit 14 is set
### out16
<code>_public_ _property_ **bool out16** [readonly]</code>

out2 is set if bit 15 (MSB) is set
### out2
<code>_public_ _property_ **bool out2** [readonly]</code>

out2 is set if bit 1 is set
### out3
<code>_public_ _property_ **bool out3** [readonly]</code>

out2 is set if bit 2 is set
### out4
<code>_public_ _property_ **bool out4** [readonly]</code>

out2 is set if bit 3 is set
### out5
<code>_public_ _property_ **bool out5** [readonly]</code>

out2 is set if bit 4 is set
### out6
<code>_public_ _property_ **bool out6** [readonly]</code>

out2 is set if bit 5 is set
### out7
<code>_public_ _property_ **bool out7** [readonly]</code>

out2 is set if bit 6 is set
### out8
<code>_public_ _property_ **bool out8** [readonly]</code>

out2 is set if bit 7 is set
### out9
<code>_public_ _property_ **bool out9** [readonly]</code>

out2 is set if bit 8 is set
### ovrf
<code>_public_ _property_ **bool ovrf** [readonly]</code>

ovrf is set if in > 65535

---
## Methods
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>

Execute is called once every scan.
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [control](/api/control) > F2B
