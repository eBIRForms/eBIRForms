using System;
using System.IO;
class Stub {
    static int Main(string[] args) {
        // Real signatures in the official package (js/eBIRTools.vbs):
        //   ebfSFTP.exe hostName port username password folder "sendName"   (RenameAndSendFile)
        //   cFTPSend.exe folder "sendName" mode hostName SSLport port username password  (RenameAndSendFile_original)
        // username/password positions differ per binary; mask from the
        // username position onward and never write those arguments in clear.
        string exe = Path.GetFileName(System.Diagnostics.Process.GetCurrentProcess().MainModule.FileName).ToLowerInvariant();
        int maskFrom = exe.StartsWith("cftpsend") ? 6 : exe.StartsWith("ebfsftp") ? 2 : 0;
        // WinSCP.exe and any unrecognized copy: mask everything - no position is trusted.
        string[] masked = new string[args.Length];
        for (int i = 0; i < args.Length; i++) masked[i] = i >= maskFrom ? "***" : args[i];
        string log = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, exe + "-stub.log");
        File.AppendAllText(log, DateTime.Now.ToString("o") + " " + exe + " invoked argc=" + args.Length + " args=" + string.Join(" ", masked) + Environment.NewLine);
        return 1;
    }
}
