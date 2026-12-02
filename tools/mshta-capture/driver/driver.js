/* mshta capture driver harness. Runs inside a copied official HTA. */
(function () {
    var fso = new ActiveXObject("Scripting.FileSystemObject");
    var outDir = fso.GetAbsolutePathName("driver-output");
    if (!fso.FolderExists(outDir)) { fso.CreateFolder(outDir); }
    var dialogCount = 0;
    var validationSucceeded = false;
    var stepErrors = 0;
    var captures = [];

    function appendText(path, text) {
        var f = fso.OpenTextFile(path, 8, true);
        f.Write(text);
        f.Close();
    }
    function writeText(path, text) {
        var f = fso.OpenTextFile(path, 2, true);
        f.Write(text);
        f.Close();
    }
    function log(line) {
        appendText(outDir + "\\driver.log", line + "\r\n");
    }
    function oneLine(value) {
        return String(value).replace(/\r/g, "\\r").replace(/\n/g, "\\n");
    }
    function jsQuote(value) {
        var s = String(value);
        s = s.replace(/\\/g, "\\\\").replace(/"/g, "\\\"");
        s = s.replace(/\r/g, "\\r").replace(/\n/g, "\\n");
        return '"' + s + '"';
    }
    function recordDialog(kind, text) {
        dialogCount++;
        if (String(text).indexOf("Validation successful") >= 0) { validationSucceeded = true; }
        log("dialog " + dialogCount + " kind " + kind + " text=" + oneLine(text));
        writeText(outDir + "\\dialog-" + dialogCount + "-" + kind + ".txt", String(text));
    }

    if (window.__driverCapturedDialogs) {
        for (var queuedDialog = 0; queuedDialog < window.__driverCapturedDialogs.length; queuedDialog++) {
            recordDialog(window.__driverCapturedDialogs[queuedDialog].kind, window.__driverCapturedDialogs[queuedDialog].text);
        }
        window.__driverCapturedDialogs = [];
    }

    window.__driverDialog = function (kind, message) { recordDialog(kind, message); };
    window.__driverConfirm = function (message) { recordDialog("confirm", message); return false; };
    window.alert = function (message) { recordDialog("alert", message); };
    window.confirm = function (message) { recordDialog("confirm", message); return false; };
    window.prompt = function (message, defaultValue) { recordDialog("prompt", message); return defaultValue || ""; };
    var __nativeActiveX = window.ActiveXObject;
    window.showModalDialog = function (url, args, options) {
        recordDialog("modal", url);
        return null;
    };
    window.open = function (url) {
        log("blocked window.open url=" + oneLine(url));
        return { closed: true, close: function () {}, document: {} };
    };
    // The official package is offline-only: the driver never submits, never
    // validates online, and every network-capable helper is a logged no-op.
    // These stubs install at load time, before any step runs; the self-test
    // below proves they are live.
    window.RenameAndSendFile = function () {
        log("blocked RenameAndSendFile " + oneLine(Array.prototype.slice.call(arguments).join(',')));
        return false;
    };
    var __nativeXHR = window.XMLHttpRequest;
    function __isHttpUrl(u) { return /^\s*https?:/i.test(String(u)); }
    window.XMLHttpRequest = function () {
        // Local package files (rdo.xml, tosa data) load through XHR too:
        // anything that is not http(s) is delegated to the real object -
        // a file-local fetch cannot reach the network, and the probe plus
        // the hosts null-routes backstop everything regardless. Only
        // http(s) is the logged no-op.
        var self = { readyState: 0, status: 0, responseText: "" };
        var delegate = null;
        self.open = function (m, u) {
            if (__isHttpUrl(u)) {
                log("blocked XMLHttpRequest.open " + oneLine(m + ' ' + u));
                return;
            }
            log("local XMLHttpRequest.open " + oneLine(m + ' ' + u));
            if (__nativeXHR) {
                delegate = new __nativeXHR();
                delegate.open(m, u, true);
            }
        };
        self.send = function () {
            if (delegate) {
                delegate.send();
                self.readyState = delegate.readyState;
                self.status = delegate.status;
                self.responseText = delegate.responseText;
                if (self.onreadystatechange) { self.onreadystatechange(); }
                if (self.onload) { self.onload(); }
                return;
            }
            log("blocked XMLHttpRequest.send");
        };
        self.setRequestHeader = function (name, value) {
            if (delegate) { delegate.setRequestHeader(name, value); return; }
            log("blocked XMLHttpRequest.setRequestHeader");
        };
        self.abort = function () { if (delegate) { delegate.abort(); } };
        self.addEventListener = function () {};
        return self;
    };
    var __blockedActiveX = function (name) {
        var o = {};
        var delegate = null;
        o.open = function (m, u) {
            if (/^\s*https?:/i.test(String(u))) {
                log("blocked ActiveX http open " + oneLine(m + ' ' + u));
                return;
            }
            log("local ActiveX http open " + oneLine(m + ' ' + u));
            if (ActiveXObject.__native) {
                delegate = new ActiveXObject.__native(name);
                delegate.open(m, u, true);
            }
        };
        o.send = function () {
            if (delegate) {
                delegate.send();
                o.readyState = delegate.readyState;
                o.status = delegate.status;
                o.responseText = delegate.responseText;
                if (o.onreadystatechange) { o.onreadystatechange(); }
                return;
            }
            log("blocked ActiveX http send");
        };
        o.setRequestHeader = function (n, v) {
            if (delegate) { delegate.setRequestHeader(n, v); return; }
            log("blocked ActiveX http setRequestHeader");
        };
        return o;
    };
    window.ActiveXObject = function (name) {
        if (/XMLHTTP|ServerXMLHTTP|WinHttp|MSXML2/i.test(String(name))) {
            log("http-class ActiveXObject " + oneLine(name));
            return __blockedActiveX(name);
        }
        log("ActiveXObject " + oneLine(name));
        if (!ActiveXObject.__native) { throw new Error('ActiveXObject unavailable'); }
        var ctor = ActiveXObject.__native;
        return new ctor(name);
    };
    window.ActiveXObject.__native = __nativeActiveX;

    // Self-test: the stubs must be live before any step runs. If this
    // fails, the driver writes SELFTEST-FAIL and finishes without steps.
    var __stubProbeCount = 0;
    try {
        var __xhrSelftest = new window.XMLHttpRequest();
        __xhrSelftest.open("GET", "http://selftest.invalid/");
        __xhrSelftest.send();
        var __axSelftest = window.ActiveXObject("MSXML2.XMLHTTP");
        __axSelftest.open("GET", "http://selftest.invalid/");
        __axSelftest.send();
        window.RenameAndSendFile("selftest");
        __stubProbeCount = 3;
    } catch (selftestErr) {
        log("SELFTEST-FAIL stub invocation threw: " + oneLine(selftestErr.message || selftestErr));
    }
    window.__driverStubSelftestOk = (__stubProbeCount === 3);
    log("stub self-test " + (window.__driverStubSelftestOk ? "ok" : "FAILED"));

    function captureText(kind, text) {
        if (typeof text === "undefined" || text === null || text === "") { return; }
        var name = kind + ".xml";
        writeText(outDir + "\\" + name, String(text));
        captures.push(kind);
        log("capture " + kind + " bytes=" + String(text).length);
    }

    if (typeof window.saveXML === "function") {
        var driverOriginalSaveXML = window.saveXML;
        window.saveXML = function (isFinalCopy) {
            var result = driverOriginalSaveXML(isFinalCopy);
            captureText(isFinalCopy ? "final-savefile" : "savefile", window.savedReturn);
            return result;
        };
    }
    if (typeof window.saveXMLsubmit === "function") {
        var driverOriginalSaveXMLSubmit = window.saveXMLsubmit;
        window.saveXMLsubmit = function (submit) {
            var result = driverOriginalSaveXMLSubmit(submit);
            captureText(submit ? "submit-plaintext" : "submit-savefile", window.savedReturn);
            return result;
        };
    }

    function elementType(el) {
        if (!el) { return "missing"; }
        if (el.type) { return String(el.type); }
        return String(el.tagName).toLowerCase();
    }
    function foundLog(el, id) {
        log("found " + id + " type " + elementType(el) + " disabled " + (!!el.disabled) + " readonly " + (!!el.readOnly));
    }
    function fireAndLog(el, id, eventName) {
        try {
            if (el.fireEvent) {
                el.fireEvent("on" + eventName);
            } else if (document.createEventObject) {
                var ev = document.createEventObject();
                ev.type = eventName;
                el.fireEvent("on" + eventName, ev);
            }
        } catch (err) {
            stepErrors++;
            log("event-error " + id + " " + eventName + "=" + oneLine(err.message || err.description || err));
        }
        log("set " + id + " " + eventName + "=" + el.value);
    }
    function resultText(value) {
        if (typeof value === "undefined") { return "undefined"; }
        if (value === null) { return "null"; }
        if (typeof value === "object") { return "[object]"; }
        return oneLine(value);
    }

    var steps = window.__MSHTA_STEPS__ || [];
    var currentStep = 0;

    function finish() {
        log("capture finish");
        var json = "{";
        json += "\"validation_succeeded\":" + (validationSucceeded ? "true" : "false") + ",";
        json += "\"dialog_count\":" + dialogCount + ",";
        json += "\"steps_completed\":" + currentStep + ",";
        json += "\"step_errors\":" + stepErrors + ",";
        json += "\"captures\":[";
        for (var i = 0; i < captures.length; i++) {
            if (i) { json += ","; }
            json += jsQuote(captures[i]);
        }
        json += "]}";
        writeText(outDir + "\\result.json", json);
        writeText(outDir + "\\done.flag", "done\r\n");
        log("driver done");
        window.setTimeout(function () {
            try { window.close(); } catch (err) {}
        }, 100);
    }

    function runStep() {
        if (!window.__driverStubSelftestOk) {
            log("SELFTEST-FAIL: network stubs not live; refusing to run any step");
            finish();
            return;
        }
        if (currentStep >= steps.length) { finish(); return; }
        var step = steps[currentStep];
        var n = currentStep + 1;
        currentStep++;
        try {
            if (typeof step.wait !== "undefined") {
                log("step " + n + " kind wait");
                log("wait ms=" + step.wait);
                window.setTimeout(runStep, parseInt(step.wait, 10));
                return;
            }
            if (typeof step.set !== "undefined") {
                var setId = String(step.set);
                log("step " + n + " kind set");
                var setEl = document.getElementById(setId);
                if (!setEl) {
                    stepErrors++;
                    log("missing " + setId);
                } else {
                    foundLog(setEl, setId);
                    if (setEl.type === 'radio' || setEl.type === 'checkbox') {
                        // Legacy IE does not check radios by .value; check by
                        // checked and drive the events a real user produces.
                        setEl.checked = (String(step.value).toLowerCase() === 'true');
                        log("set " + setId + " checked=" + setEl.checked);
                        fireAndLog(setEl, setId, "click");
                        fireAndLog(setEl, setId, "change");
                        fireAndLog(setEl, setId, "blur");
                    } else {
                        setEl.value = String(step.value);
                        log("set " + setId + " direct=" + setEl.value);
                        fireAndLog(setEl, setId, "keyup");
                        fireAndLog(setEl, setId, "change");
                        fireAndLog(setEl, setId, "blur");
                    }
                }
                runStep();
                return;
            }
            if (typeof step.click !== "undefined") {
                var clickId = String(step.click);
                log("step " + n + " kind click");
                var clickEl = document.getElementById(clickId);
                if (!clickEl) {
                    stepErrors++;
                    log("missing " + clickId);
                } else {
                    foundLog(clickEl, clickId);
                    if (clickEl.type === 'radio' || clickEl.type === 'checkbox') {
                        clickEl.checked = true;
                    }
                    clickEl.click();
                    log("click " + clickId + " checked=" + (!!clickEl.checked) + " value=" + clickEl.value);
                }
                runStep();
                return;
            }
            if (typeof step.call !== "undefined") {
                var expression = String(step.call);
                log("step " + n + " kind call");
                var result;
                try {
                    result = eval(expression);
                    log("call " + expression + " result=" + resultText(result));
                } catch (callErr) {
                    stepErrors++;
                    log("call-error " + expression + "=" + oneLine(callErr.message || callErr.description || callErr));
                }
                runStep();
                return;
            }
            stepErrors++;
            log("step " + n + " kind unknown");
            runStep();
        } catch (err) {
            stepErrors++;
            log("step-error " + n + "=" + oneLine(err.message || err.description || err));
            runStep();
        }
    }

    function readyNow() {
        if (!document.getElementById("frmMain")) { return false; }
        if (!document.getElementById("TaxTypeCode1")) { return false; }
        return true;
    }

    var readyTries = 0;
    function waitReady() {
        readyTries++;
        if (readyNow() || readyTries > 100) {
            log("driver ready tries=" + readyTries + " ready=" + readyNow());
            runStep();
        } else {
            window.setTimeout(waitReady, 100);
        }
    }

    log("driver harness start");
    window.setTimeout(waitReady, 100);
})();
