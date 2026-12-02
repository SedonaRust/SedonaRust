[![Sedona](../../logo.png)](/)
# Test
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > Test

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    sys::Test
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public abstract  class <b style='font-weight:bolder'>Test</b>  </code>

Test is the base class for test classes which are
automatically registered into the test suite.  Any
method which begins with "test" is automatically
added as a test case for the test class.  Tests themselves
are written as a series of assert statements.

---
## Fields
<dl>

---
## Methods
### main
<code>_public_ _static_ **int main()**</code>

This is the main routine for running the test suite.
The compiler generates the table of test functions
during scode compilation.
### startApp
<code>_public_ _static_ **void startApp()**</code>

Start the App. 
Helpful for calling tests individually
### unitTest
<code>_public_ _static_ **int unitTest([Str](/api/sys/Str) qname)**</code>

This is to call individual test of a given type
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > Test
