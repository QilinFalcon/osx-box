# The shader translation

`crates/hayt-shader` turns the console's RDNA 2 programs into Metal's: straight into AIR, or, for the few it cannot
write, into DXIL for Apple's converter (`tools/metal/bridge`). It is the shader crate of Hayt at commit 2729336, itself
made from WinMac's. GPL-3.0-or-later, see `LICENSE` and `NOTICE`; whoever passes the host on passes it on under these terms.

It is changed here from now on. Any change in `crates/hayt-shader`, its tests too, makes every program anew at the next start.
