
' control probe: one wininet (MSXML2.XMLHTTP) fetch of example.com, cache-busted
Dim fso, x, out
Set fso = CreateObject("Scripting.FileSystemObject")
On Error Resume Next
Randomize
Dim url : url = "http://example.com/?nc=" & CStr(Int(Rnd() * 1e10))
Err.Clear
Set x = CreateObject("MSXML2.XMLHTTP")
x.open "GET", url, False
x.send
Dim e : e = Err.Number
Dim st, ln
If e = 0 Then st = x.status : ln = Len(x.responseText)
Set out = fso.CreateTextFile("control-result.txt", True)
If e <> 0 Then
    out.WriteLine "FAIL err=" & e
Else
    out.WriteLine "status=" & st & " len=" & ln
End If
out.Close
