# PR #1205 — Two-Line Box Type-Size Split Proof (Linux HTML)

A long value in a two-line box splits at the box's own type size.

## BIR Form 1600-WP (`1600wp-2010`, `.fh19`, `8.064pt` → `8.06pt`)

Rendered via the Linux HTML print path (`bir_print::frozen_html::filled_document` + `print_html::prepare_html` + `print_html::staticize`) with long demo values in Items 8, 9, and 11:

- **Item 8** (`frm1600WP:txtTaxpayerName`, `p1c21`): `METROPOLITAN MANILA RACE TRACK OPERATORS AND CONSOLIDATED GAMING ENTERTAINMENT CORPORATION OF THE PHILIPPINES INCORPORATED` — splits onto two lines at `8.06pt` with no overflow sheet.
- **Item 9** (`frm1600WP:txtAddress`, `p1c25`): `UNIT 1408 TOWER TWO ORTIGAS CENTER BARANGAY SAN ANTONIO PASIG CITY METRO MANILA PHILIPPINES SUITE 1408` — splits onto two lines at `8.06pt` with no overflow sheet.
- **Item 11** (`p1c27`): `PHILIPPINE ECONOMIC ZONE AUTHORITY SPECIAL TAX RELIEF INCENTIVE AGREEMENT`.

### Items 8, 9, and 11
![1600WP Items 8, 9, and 11](1600wp-items-8-9-11.png)

### Page 1
![1600WP Page 1](1600wp-page1.png)
