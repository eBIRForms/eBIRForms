// Run an official form page with its own scripts, enter values the way a
// filer does, and return what the official saveXMLsubmit() writes.
//
// Usage: node runtime.js <BIR-FormXXXX.hta> <inputs.json>
//
// inputs.json is an ordered list of steps:
//   [{"set": "frm2553:txt14C", "value": "1234.5"},   // type, then blur/change
//    {"click": "frm2553:optQtr:_1"},                  // radio / checkbox
//    {"call": "computeTaxDue('frm2553:txt14C','frm2553:txt14D','frm2553:txt14E')"},
//    {"wait": 300}]                                   // let page timers run
// The official event handlers compute and format every derived value. Windows-only
// pieces (ActiveX, VBScript, file dialogs) are stubbed; alert() texts are reported
// on stderr so validation messages can be compared too.
'use strict';
const fs = require('fs');
const path = require('path');
const { JSDOM, VirtualConsole } = require('jsdom');
const { load, setValue, ieXmpText } = require('./official');

const [htaPath, inputsPath] = process.argv.slice(2);
const steps = JSON.parse(fs.readFileSync(inputsPath, 'utf8'));
const { html, loop } = load(htaPath);
const edgeDocumentMode = /<meta[^>]*IE=edge/i.test(html);
const alerts = [];
// Files the page writes (path -> content), to capture the upload file.
const written = new Map();

const virtualConsole = new VirtualConsole();
virtualConsole.on('jsdomError', (e) => {
  if (!/Could not parse CSS|Not implemented/.test(e.message)) process.stderr.write('jsdom: ' + e.message + (process.env.RUNTIME_DEBUG && e.detail && e.detail.stack ? '\n' + e.detail.stack : '') + '\n');
});

function inert() {
  // Any ActiveX object: every property is a function returning another inert object.
  const target = function () {};
  return new Proxy(target, {
    get: (_, prop) => (prop === Symbol.toPrimitive ? () => '' : prop === 'length' ? 0 : inert()),
    apply: () => inert(),
    construct: () => inert(),
  });
}

// Scripting.FileSystemObject backed by the official package directory, so
// the page loads xml/atcCodes.xml, xml/rdo.xml and friends as it does on
// Windows. Writes are discarded.
const packageDir = path.resolve(path.dirname(htaPath), '..');
function resolvePackagePath(p) {
  const rel = String(p).replace(/\\/g, '/').replace(/^[A-Za-z]:\/eBIRForms\//i, '');
  return path.isAbsolute(rel) ? rel : path.join(packageDir, rel);
}
function textStream(content) {
  const lines = content.split(/\r?\n/);
  let at = 0;
  return {
    ReadAll: () => content,
    ReadLine: () => lines[at++] || '',
    get AtEndOfStream() { return at >= lines.length; },
    Write: () => {}, WriteLine: () => {}, Close: () => {},
  };
}
function fileSystemObject() {
  return {
    FileExists: (p) => fs.existsSync(resolvePackagePath(p)),
    FolderExists: (p) => fs.existsSync(resolvePackagePath(p)),
    OpenTextFile: (p) => {
      const file = resolvePackagePath(p);
      return textStream(fs.existsSync(file) ? fs.readFileSync(file, 'utf8') : '');
    },
    CreateTextFile: (p) => {
      const stream = textStream('');
      const parts = [];
      stream.Write = (t) => parts.push(String(t));
      stream.WriteLine = (t) => parts.push(String(t) + '\r\n');
      stream.Close = () => { written.set(String(p), parts.join('')); };
      // COM members are case-insensitive in JScript (xmlFile.write/close).
      stream.write = stream.Write; stream.writeLine = stream.WriteLine; stream.close = stream.Close;
      return stream;
    },
    GetAbsolutePathName: (p) => resolvePackagePath(p),
    GetFolder: () => inert(),
    DeleteFile: () => {}, CreateFolder: () => {}, MoveFile: () => {}, CopyFile: () => {},
    Drives: inert(),
  };
}

// Microsoft.XMLDOM over the package files (js/tax-rate-helper.js loads
// xml/taxRate.xml this way). That file starts with a comment *before* its
// XML declaration; we parse it as BIR clearly intends (the declaration is
// dropped), so the official rates load. Whether IE's MSXML tolerates the
// misplaced declaration can't be checked here; if it doesn't, the official
// page keeps its "0%" defaults.
function xmlDom(window) {
  const doc = {
    async: true,
    parseError: { errorCode: 0, reason: '', line: 0 },
    documentElement: null,
    load(p) {
      const file = resolvePackagePath(String(p).replace(/^\.\.\//, ''));
      if (!fs.existsSync(file)) { this.parseError = { errorCode: 1, reason: 'missing', line: 0 }; return false; }
      return this.loadXML(fs.readFileSync(file, 'utf8'));
    },
    loadXML(text) {
      const cleaned = text.replace(/<\?xml[^?]*\?>/, '');
      const parsed = new window.DOMParser().parseFromString('<__root>' + cleaned + '</__root>', 'application/xml');
      if (parsed.getElementsByTagName('parsererror').length) { this.parseError = { errorCode: 1, reason: 'parse', line: 0 }; return false; }
      this.parsed = parsed;
      this.documentElement = parsed.documentElement.firstElementChild;
      return true;
    },
    getElementsByTagName(name) { return this.parsed ? this.parsed.getElementsByTagName(name) : []; },
    selectNodes(xpath) { return this.parsed ? this.parsed.getElementsByTagName(xpath.split('/').pop()) : []; },
  };
  return doc;
}

const dom = new JSDOM(html, {
  url: 'file://' + path.resolve(htaPath),
  runScripts: 'dangerously',
  resources: 'usable',
  virtualConsole,
  beforeParse(window) {
    window.ActiveXObject = function (progId) {
      if (/FileSystemObject/i.test(String(progId))) return fileSystemObject();
      if (/XMLDOM|DOMDocument/i.test(String(progId))) return xmlDom(window);
      return inert();
    };
    // JScript's Enumerator (drive listing): an empty collection.
    window.Enumerator = function () {
      return { atEnd: () => true, moveNext: () => {}, item: () => inert(), moveFirst: () => {} };
    };
    // IE XML nodes expose .text (textContent).
    if (!Object.getOwnPropertyDescriptor(window.Node.prototype, 'text')) {
      Object.defineProperty(window.Element.prototype, 'text', {
        configurable: true,
        get() { return this.textContent; },
      });
    }
    // Legacy JScript (IE compatibility mode, no X-UA-Compatible meta) rounds
    // toFixed on the shortest round-trip decimal representation, half up -
    // unlike modern spec JS, which rounds the exact binary double. The official
    // forms run in mshta legacy mode, so goldens must be generated with these
    // semantics. Evidence: oracle-parity sweep, forms without X-UA-Compatible.
    window.Number.prototype.toFixed = function legacyToFixed(digits) {
      const v = this.valueOf();
      if (Number.isNaN(v)) return 'NaN';
      if (!isFinite(v)) return (v < 0 ? '-' : '') + 'Infinity';
      if (edgeDocumentMode && Math.abs(v) >= 1e21) return String(v);
      const neg = v < 0;
      let s = String(Math.abs(v));
      // normalize exponent notation into plain decimal digits
      if (/e/i.test(s)) {
        const [mant, expStr] = s.split(/e/i);
        const exp = parseInt(expStr, 10);
        const [w, f = ''] = mant.split('.');
        const digitsAll = (w + f).replace(/^0+/, '') || '0';
        const point = w.length + exp;
        if (point <= 0) s = '0.' + '0'.repeat(-point) + digitsAll;
        else if (point >= digitsAll.length) s = digitsAll + '0'.repeat(point - digitsAll.length);
        else s = digitsAll.slice(0, point) + '.' + digitsAll.slice(point);
      }
      const [whole, frac = ''] = s.split('.');
      // round half-up at the digit boundary on the shortest representation
      const all = whole + frac;
      const cut = whole.length + digits;
      let carry = 0;
      let res;
      if (cut >= all.length) {
        res = all + '0'.repeat(cut - all.length);
      } else {
        const kept = all.slice(0, cut).split('').map(Number);
        const dropped = all.slice(cut);
        if (dropped[0] >= '5') {
          carry = 1;
          for (let i = kept.length - 1; i >= 0 && carry; i--) {
            kept[i] += carry; carry = kept[i] >= 10 ? 1 : 0; if (carry) kept[i] -= 10;
          }
        }
        res = (carry ? '1' : '') + kept.join('');
        if (carry) { // shift the decimal point one left
          res = res.slice(0, 1) + res.slice(1);
        }
      }
      const wl = whole.length + (res.length - (whole.length + digits));
      const w = res.slice(0, wl) || '0';
      const fr = (res.slice(wl) + '0'.repeat(digits)).slice(0, digits);
      return (neg ? '-' : '') + w + (digits > 0 ? '.' + fr : '');
    };
    window.alert = (msg) => alerts.push(String(msg));
    window.confirm = () => true;
    window.prompt = () => '';
    window.print = () => {};
    window.showModalDialog = () => undefined;
    window.execScript = () => {};
    // VBScript helpers from js/eBIRTools.vbs.
    window.ValidateTinWChkDgt = () => 0;
    window.EncryptFile = () => 0;
    window.RenameAndSendFile = () => 0;
  },
});

// Many forms finish startup in a timer (2551Q: setInterval(sleeptime, 300)
// loads ATCs and runs init()). Let those run before typing, and let handler
// timers settle before serializing.
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
dom.window.addEventListener('load', async () => {
  ieXmpText(dom.window.document);
  await sleep(Number(process.env.RUNTIME_SETTLE_MS || 1500));
  const w = dom.window;
  const doc = w.document;
  // HTAs run in IE7 mode, where an unknown input type such as "number"
  // is a text box (1707v2021 Schedule 2 shares, row A).
  for (const el of doc.querySelectorAll('input[type="number"]')) el.type = 'text';
  const fire = (el, type) => el.dispatchEvent(new w.Event(type, { bubbles: true }));
  for (const step of steps) {
    try {
      if (step.call) { w.eval(step.call); continue; }
      if (step.wait) { await sleep(Number(step.wait)); continue; }
      const el = doc.getElementById(step.set || step.click);
      if (!el) { process.stderr.write('no control: ' + (step.set || step.click) + '\n'); continue; }
      if (step.click) { el.checked = true; el.click(); fire(el, 'change'); continue; }
      fire(el, 'focus');
      setValue(doc, el, step.value);
      fire(el, 'keyup');
      fire(el, 'change');
      fire(el, 'blur');
    } catch (e) {
      process.stderr.write(`step ${JSON.stringify(step)} threw: ${e.message}\n`);
    }
  }
  await sleep(500);
  let out;
  if (process.env.OFFICIAL_LOOP === 'submit') {
    try {
      out = w.eval('var d = document;\n' + loop +
        "\nallXML += tab + d.getElementById('xmlClose').innerHTML + '0';\nallXML;");
    } catch (e) {
      process.stderr.write('submit loop threw: ' + e.message + '\n');
      process.exitCode = 1;
      return;
    }
  } else {
    // What the official submit uploads: the file saveEncryptedProfile(true)
    // writes under IAF_RDO_Copy/ before EncryptFile() encrypts it.
    try {
      w.eval('saveEncryptedProfile(true)');
    } catch (e) {
      process.stderr.write('saveEncryptedProfile threw: ' + e.message + '\n' + (process.env.RUNTIME_DEBUG ? e.stack + '\n' : ''));
    }
    const upload = [...written].filter(([p]) => /IAF_RDO_Copy/i.test(p)).pop();
    if (!upload) {
      process.stderr.write('no IAF_RDO_Copy file was written; files: ' + JSON.stringify([...written.keys()]) + '\n');
      if (alerts.length) process.stderr.write('alerts: ' + JSON.stringify(alerts) + '\n');
      process.exitCode = 1;
      return;
    }
    out = upload[1];
  }
  if (alerts.length) process.stderr.write('alerts: ' + JSON.stringify(alerts) + '\n');
  process.stdout.write(out);
  w.close();
});
