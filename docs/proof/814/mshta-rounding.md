Windows Server 2022 build 20348.5622, mshta 11.00.20348.1; System32 64-bit and SysWOW64 32-bit give identical output.

LEGACY (no X-UA meta; documentMode = 5; engine JScript 11.0.16384):
(4.1*15.0/100.0).toFixed(2) = 0.61
(1.15*3).toFixed(1) = 3.4
(20100.1*5/100).toFixed(2) = 1005.01
(12345.6785).toFixed(3) = 12345.679
(1.005).toFixed(2) = 1.01
(1.045).toFixed(2) = 1.05
(8.345).toFixed(2) = 8.35
(0.615).toFixed(2) = 0.62
(0.6149999999999999).toFixed(2) = 0.61
(2.675).toFixed(2) = 2.68
(1.0049999999999999).toFixed(2) = 1.01
(123456789.125).toFixed(2) = 123456789.13
(0.1+0.2).toFixed(1) = 0.3
(0.1+0.2).toFixed(20) = 0.30000000000000004000
(-0.125).toFixed(2) = -0.13
(-1.005).toFixed(2) = -1.01
(-0).toFixed(2) = 0.00
(0.5).toFixed(0) = 1
(1.5).toFixed(0) = 2
(2.5).toFixed(0) = 3
(1e21).toFixed(2) = 1000000000000000000000.00
(0.000001).toFixed(7) = 0.0000010
(4.1*15.0/100.0).toString() = 0.6149999999999999
(1.15*3).toString() = 3.4499999999999997
(0.1+0.2).toString() = 0.30000000000000004
(123456789.125).toString() = 123456789.125
(1/3).toString() = 0.3333333333333333
(0.6149999999999999).toString() = 0.6149999999999999

IE=edge (meta first in head; documentMode = 11; same engine string): IDENTICAL on every line, except (1e21).toFixed(2) = 1e+21.
