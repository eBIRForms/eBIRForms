' dialog-watcher.vbs - auto-dismisses IE script-error dialogs during a
' capture (clicks Yes/continue, exactly what a human operator does) and logs
' every dismissal. Args: <log-path> <minutes-to-run>
Dim sh, fso, logf
Set sh = CreateObject("WScript.Shell")
Set fso = CreateObject("Scripting.FileSystemObject")
Dim logPath, minutes
logPath = WScript.Arguments(0)
minutes = 20
If WScript.Arguments.Count > 1 Then minutes = CDbl(WScript.Arguments(1))
Dim deadline
deadline = Now + TimeSerial(0, minutes, 0)
Do While Now < deadline
    If sh.AppActivate("Script Error") Then
        WScript.Sleep 300
        If sh.AppActivate("Script Error") Then
            Set logf = fso.OpenTextFile(logPath, 8, True)
            logf.WriteLine Now & " dismissed script error dialog"
            logf.Close
            sh.SendKeys "y"
            WScript.Sleep 500
        End If
    End If
    WScript.Sleep 700
Loop
