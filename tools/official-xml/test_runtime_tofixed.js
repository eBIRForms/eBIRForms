#!/usr/bin/env node
// Verifies the exact toFixed shim embedded in runtime.js against the real-mshta
// oracle committed at docs/proof/814/mshta-rounding.md.
const fs = require('fs');
const path = require('path');

const source = fs.readFileSync(path.join(__dirname, 'runtime.js'), 'utf8');
const match = source.match(/window\.Number\.prototype\.toFixed = function legacyToFixed\(digits\) \{[\s\S]*?\n    \};/);
if (!match) throw new Error('runtime.js toFixed shim not found');

function load(edgeDocumentMode) {
  const window = { Number: { prototype: {} } };
  new Function('window', 'edgeDocumentMode', `${match[0]}\nreturn window.Number.prototype.toFixed;`)(window, edgeDocumentMode);
  return window.Number.prototype.toFixed;
}

const cases = [
  [4.1 * 15.0 / 100.0, 2, '0.61', '0.61'],
  [1.15 * 3, 1, '3.4', '3.4'],
  [20100.1 * 5 / 100, 2, '1005.01', '1005.01'],
  [12345.6785, 3, '12345.679', '12345.679'],
  [1.005, 2, '1.01', '1.01'],
  [1.045, 2, '1.05', '1.05'],
  [8.345, 2, '8.35', '8.35'],
  [0.615, 2, '0.62', '0.62'],
  [0.6149999999999999, 2, '0.61', '0.61'],
  [2.675, 2, '2.68', '2.68'],
  [1.0049999999999999, 2, '1.01', '1.01'],
  [123456789.125, 2, '123456789.13', '123456789.13'],
  [0.1 + 0.2, 1, '0.3', '0.3'],
  [0.1 + 0.2, 20, '0.30000000000000004000', '0.30000000000000004000'],
  [-0.125, 2, '-0.13', '-0.13'],
  [-1.005, 2, '-1.01', '-1.01'],
  [-0, 2, '0.00', '0.00'],
  [0.5, 0, '1', '1'],
  [1.5, 0, '2', '2'],
  [2.5, 0, '3', '3'],
  [1e21, 2, '1000000000000000000000.00', '1e+21'],
  [0.000001, 7, '0.0000010', '0.0000010'],
];

for (const [value, digits, legacyExpected, edgeExpected] of cases) {
  for (const [edge, expected] of [[false, legacyExpected], [true, edgeExpected]]) {
    const actual = load(edge).call(value, digits);
    if (actual !== expected) {
      throw new Error(`${edge ? 'edge' : 'legacy'} (${value}).toFixed(${digits}) = ${actual}, expected ${expected}`);
    }
  }
}
for (const [value, expected] of [[NaN, 'NaN'], [Infinity, 'Infinity'], [-Infinity, '-Infinity']]) {
  const actual = load(false).call(value, 2);
  if (actual !== expected) throw new Error(`legacy (${value}).toFixed(2) = ${actual}, expected ${expected}`);
}
console.log(`runtime toFixed shim: ${cases.length} mshta oracle lines pass in legacy and IE=edge modes`);
