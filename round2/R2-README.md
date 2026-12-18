# Print consistency round 2: R2 proof pictures

All pictures are 600 dpi close-ups of the app's own print output (sample data only). "Before" is R1 (html-removal/print-fidelity-r2 424010613); "After" is R2 (3c8a18601).

## R2: a typed number in a column of peso amounts prints like the amounts beside it

- A fair market value or zonal value typed without separators (1800 Schedule B, 1801 Schedules 1 and 1A) prints grouped in thousands with two decimals, on the form's pages and on its continuation sheets: "1500000" prints "1,500,000.00", "1750000.50" prints "1,750,000.50".
- A number typed in a column whose right-hand cells are peso amounts joins them on the right and prints like them. 1702MX is a whole-peso form: "900000" prints "900,000".
- Counts and years print as typed (2200AN "Number of Units", the 1702MX "Year Incurred"), and so does any text that is not a number.
- Print only: the stored and the filed values are the typed ones.

Native check, all 44 forms (91 blank pages, 214 filled pages), before -> after: 402 -> 402 blank and 329 -> 329 filled, every check unchanged.

A pixel comparison of every page (305) found changes only on 1702MX pages 2 and 3, 1800 pages 2 and 4, and 1801 pages 2 to 4.

| Form | Picture |
| --- | --- |
| 1702MX-1225-sched6 page 2 | [R2-1702MX-p2-items16-22](R2-1702MX-p2-items16-22-600dpi.png) |
| 1702MX-0625-fiscal page 3 | [R2-1702MX-p3-schedule5](R2-1702MX-p3-schedule5-600dpi.png) |
| 1800-03112025 page 2 | [R2-1800-p2-scheduleB](R2-1800-p2-scheduleB-600dpi.png) |
| 1800-03112025 page 4 | [R2-1800-p4-continuation-scheduleB](R2-1800-p4-continuation-scheduleB-600dpi.png) |
| 1801-09152025 page 2 | [R2-1801-p2-schedule1-1A](R2-1801-p2-schedule1-1A-600dpi.png) |
| 1801-09162025 page 3 | [R2-1801-p3-continuation-schedule1](R2-1801-p3-continuation-schedule1-600dpi.png) |
| 1801-09162025 page 4 | [R2-1801-p4-continuation-schedule1A](R2-1801-p4-continuation-schedule1A-600dpi.png) |
