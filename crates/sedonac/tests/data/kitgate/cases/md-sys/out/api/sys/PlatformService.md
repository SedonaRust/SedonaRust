[![Sedona](../../logo.png)](/)
# PlatformService
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > PlatformService

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      [sys::Service](/api/sys/Service)
        sys::PlatformService
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>PlatformService</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/platform.png&#x22;]</code>


PlatformService is a service designed for a
specific hardware/OS platform.

---
## Fields
<dl>
### memAvailable
<code>_public_ _property_ **long memAvailable** [readonly]</code>

The amount of available runtime memory, in bytes. This property
must be updated during execute()
### netConfigError
<code>_public_ _static_ _const_ _define_ **int netConfigError**</code>

Network failed due to configuration error
### netFatal
<code>_public_ _static_ _const_ _define_ **int netFatal**</code>

Network interface has fatal error
### netInitializing
<code>_public_ _static_ _const_ _define_ **int netInitializing**</code>

Network interface is initializing
i.e. acquiring DHCP address or joining RF network
### netOk
<code>_public_ _static_ _const_ _define_ **int netOk**</code>

Network interface is operational
### platformId
<code>_public_ _inline_ _property_ **[Buf](/api/sys/Buf) platformId** [summary=false, asStr, readonly, max=128]</code>

The platform identifier which defines how this
Sedona device should be provisioned.
### platformVer
<code>_public_ _inline_ _property_ **[Buf](/api/sys/Buf) platformVer** [summary=false, asStr, readonly, max=17]</code>

The platform version.  This should be a Dewey Decimal style
version (x.y.z).  The default value is "0" and should be used
to indicate that the platform does not have a meaningful concept
for platform version.

---
## Methods
### canHibernate
<code>_public_ _virtual_ _override_ **bool canHibernate()**</code>

By default, a Platform Service assumes that the platform does not
support hibernation, so this method always returns false.  If your
platform supports hibernation, you should override this method to
return true.
### execute
<code>_public_ _virtual_ _override_ **void execute()**</code>
### getNetworkState
<code>_public_ _virtual_ **int getNetworkState()**</code>

Return the current state of the network interface.  For devices
that support multiple interfaces, return the state of the primary
network interface on the platform.
### init
<code>_public_ _virtual_ **int init([Str](/api/sys/Str)[] args, int argsLen)**</code>

Initialize the platform with the command line arguments.
Return 0 on success.  Return  non-zero on failure, which will
terminate the process.
### lookup
<code>_public_ _static_ **[PlatformService](/api/sys/PlatformService) lookup()**</code>

Lookup the platform service for this VM.  Return null
if the application hasn't booted yet or is missing
a platform service.
### notify
<code>_public_ _virtual_ **void notify([Str](/api/sys/Str) key, [Str](/api/sys/Str) val)**</code>

Notify the platform of a name/value pair setting
or state change.
### reboot
<code>_public_ _action_ **void reboot()** [confirmRequired]</code>

Action to reboot the entire host platform.  This typically
means to reboot the entire operating system.
### refreshMemory
<code>_public_ _virtual_ **void refreshMemory()**</code>

Update the memAvailable property to reflect the current
amount of available memory.
### restart
<code>_public_ _action_ **void restart()** [confirmRequired]</code>

Action to restart the Sedona application on the host platform.
This typically means restart just the Sedona process.
### start
<code>_public_ _virtual_ _override_ **void start()**</code>
### updatePlatformId
<code>_public_ **void updatePlatformId([Str](/api/sys/Str) id)**</code>

Convenience to set the platformId property, and call changed()
### updatePlatformVer
<code>_public_ **void updatePlatformVer([Str](/api/sys/Str) ver)**</code>

Convenience to set the platformVer property, and call changed()
### workDuringFreeTime
<code>_public_ _virtual_ **bool workDuringFreeTime(long nsUntilDeadline)**</code>

Returns true if the platform wants to the App to invoke work() again on
all Services during free time before the next App execute needs to begin.

For Apps with long scanPeriods (greater than 50ms), this allows Services 
to respond to network traffic or other asynchronous events multiple times 
during a single scanPeriod - even if the service didn't have any immediate 
work to do.  

i.e. - Sox services responds to a poll request, but then has no further
work, nor doing any other services.  A few ms later, another poll request 
comes in.  If this method returns false, no further workd will be done 
until the beginning of the next scan period  If this method returns true, 
work() will be called on all services again and the poll request will
be handled before the next scanPeriod.  

nsUntilDeadline represents the time remaining before the next App 
execute() cycle again.  Depending on the underlying OS/system 
architecture, the platform may want to sleep or otherwise relinquish the 
CPU for some fraction of nsUntilDeadline before returning and
allowing App to call service work again.

See also the Apps chapter in Sedona docs
### yield
<code>_public_ _virtual_ **void yield(long yieldTime)**</code>

Inform platform that SVM will be exiting with Err.yield and needs
to be scheduled to run again (via resume in vm.c) in ns nanoseconds to meet
the desired App.scanPeriod value.

If the application overruns its scan period, yieldTime will be negative.
In this case the VM should be scheduled to run again as soon as possible.

See also the Apps chapter in Sedona docs
### yieldRequired
<code>_public_ _virtual_ **bool yieldRequired()**</code>

Return true if App must yield CPU by exiting VM each cycle.

Platforms that support pre-emptive multitasking should return false
since App can sleep to yield CPU.

Cooperative multitasking platforms that expect tasks to run to
completion and return so other tasks can execute should return true.

See also the Apps chapter in Sedona docs
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > PlatformService
