
using System;
using System.IO;
class Stub {
    static int Main(string[] args) {
        string log = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "cFTPSend-stub.log");
        string[] masked = new string[args.Length];
        // the real invocation passes: folder "sendName" mode host port user password...
        // mask trailing credential-like arguments: mask every argument after the 4th
        for (int i = 0; i < args.Length; i++) masked[i] = i >= 4 ? "***" : args[i];
        File.AppendAllText(log, DateTime.Now.ToString("o") + " cFTPSend-stub invoked args=" + string.Join(" ", masked) + Environment.NewLine);
        return 1;
    }
}
