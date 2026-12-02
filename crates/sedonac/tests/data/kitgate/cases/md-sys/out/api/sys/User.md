[![Sedona](../../logo.png)](/)
# User
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > User

---
## Inheritance
<pre class='inheritance'>
[sys::Obj](/api/sys/Obj)
  [sys::Virtual](/api/sys/Virtual)
    [sys::Component](/api/sys/Component)
      sys::User
</pre>
<code style='color:darkgreen;font-weight:bold;font-size:120%'>public  class <b style='font-weight:bolder'>User</b>  </code><code style='color:darkblue;font-weight:bold'>
[niagaraIcon=&#x22;module://icons/x16/user.png&#x22;]</code>


User models a user account used for network authentication 
and authorization.  Users are stored as children of the UserService.
The user name is the component's name (limited to 7 chars).

---
## Fields
<dl>
### ai
<code>_public_ _static_ _const_ _define_ **int ai**</code>
### ar
<code>_public_ _static_ _const_ _define_ **int ar**</code>
### aw
<code>_public_ _static_ _const_ _define_ **int aw**</code>
### cred
<code>_public_ _inline_ _property_ **[Buf](/api/sys/Buf) cred** [config, max=20]</code>

This is the credentials 160 bit SHA-1 digest of 
the UTF-8 string "username:password".
### oi
<code>_public_ _static_ _const_ _define_ **int oi**</code>
### or
<code>_public_ _static_ _const_ _define_ **int or**</code>
### ow
<code>_public_ _static_ _const_ _define_ **int ow**</code>
### perm
<code>_public_ _property_ **int perm** [config]</code>

Permissions mask which grant this user specific permissions
in the four security groups.  Each byte in the permission mask
is a bitmask of the 7 permissions for groups 0 to 3.
### prov
<code>_public_ _property_ **byte prov** [config]</code>

Permissions mask for provisioning.
### provApp
<code>_public_ _static_ _const_ _define_ **int provApp**</code>
### provKits
<code>_public_ _static_ _const_ _define_ **int provKits**</code>
### provSvm
<code>_public_ _static_ _const_ _define_ **int provSvm**</code>
### ua
<code>_public_ _static_ _const_ _define_ **int ua**</code>

---
## Methods
### canProv
<code>_public_ **bool canProv([Str](/api/sys/Str) uri)**</code>

Can this user provisiong (read/write) the specified file.
### has
<code>_public_ **bool has([Component](/api/sys/Component) c, int hasPerm)**</code>

Return if this user has the specified permission 
on the given component.
### permFor
<code>_public_ **int permFor([Component](/api/sys/Component) c)**</code>

Return the permissions available .
</dl>

---
[Doc Home](/) > [API Index](/api/api) > [sys](/api/sys) > User
