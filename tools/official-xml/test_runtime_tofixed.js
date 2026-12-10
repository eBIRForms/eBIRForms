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

const oracle = fs.readFileSync(path.join(__dirname, '../../docs/proof/814/mshta-rounding.md'), 'utf8');
const cases = [];
for (const line of oracle.split(/\r?\n/)) {
  const match = line.match(/^\((.+)\)\.toFixed\((\d+)\) = (.+)$/);
  if (!match) continue;
  const [, expression, digitsText, legacyExpected] = match;
  if (!/^[0-9eE+\-*/.() ]+$/.test(expression)) throw new Error(`unsafe oracle expression: ${expression}`);
  const value = Function(`return (${expression})`)();
  const digits = Number(digitsText);
  const edgeExpected = expression === '1e21' && digits === 2 ? '1e+21' : legacyExpected;
  cases.push([value, digits, legacyExpected, edgeExpected, line]);
}
if (cases.length !== 22) throw new Error(`expected 22 mshta toFixed lines, parsed ${cases.length}`);
if (!oracle.includes('except (1e21).toFixed(2) = 1e+21')) throw new Error('mshta edge 1e21 exception missing');

for (const [value, digits, legacyExpected, edgeExpected, line] of cases) {
  for (const [edge, expected] of [[false, legacyExpected], [true, edgeExpected]]) {
    const actual = load(edge).call(value, digits);
    if (actual !== expected) {
      throw new Error(`${edge ? 'edge' : 'legacy'} ${line}: got ${actual}, expected ${expected}`);
    }
  }
}
for (const [value, expected] of [[NaN, 'NaN'], [Infinity, 'Infinity'], [-Infinity, '-Infinity']]) {
  const actual = load(false).call(value, 2);
  if (actual !== expected) throw new Error(`legacy (${value}).toFixed(2) = ${actual}, expected ${expected}`);
}
console.log(`runtime toFixed shim: ${cases.length} mshta oracle lines pass in legacy and IE=edge modes`);
