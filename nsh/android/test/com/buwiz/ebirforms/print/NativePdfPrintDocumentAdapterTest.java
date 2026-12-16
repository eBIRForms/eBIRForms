package com.buwiz.ebirforms.print;

import android.os.ParcelFileDescriptor;
import android.print.PageRange;
import android.print.AdapterTestCallbacks.LayoutResult;
import android.print.AdapterTestCallbacks.WriteResult;
import java.io.File;
import java.nio.file.Files;
import java.util.Arrays;

/** Emulator proof for the adapter: write one PDF through the same callbacks the print framework uses. */
public final class NativePdfPrintDocumentAdapterTest {
    public static void main(String[] args) throws Exception {
        if (args.length != 2) {
            throw new IllegalArgumentException("usage: NativePdfPrintDocumentAdapterTest <input.pdf> <output.pdf>");
        }
        byte[] input = Files.readAllBytes(new File(args[0]).toPath());
        File outputFile = new File(args[1]);
        outputFile.delete();
        ParcelFileDescriptor output = ParcelFileDescriptor.open(
                outputFile,
                ParcelFileDescriptor.MODE_READ_WRITE | ParcelFileDescriptor.MODE_CREATE);
        NativePdfPrintDocumentAdapter adapter = new NativePdfPrintDocumentAdapter(input, "proof.pdf", 1);
        LayoutResult layout = new LayoutResult();
        adapter.onLayout(null, null, null, layout, null);
        if (layout.failure != null) {
            throw new IllegalStateException("layout failed: " + layout.failure);
        }
        if (layout.pageCount != 1) {
            throw new IllegalStateException("layout did not report the adapter page count");
        }
        WriteResult subset = new WriteResult();
        ParcelFileDescriptor subsetOutput = ParcelFileDescriptor.open(
                outputFile,
                ParcelFileDescriptor.MODE_READ_WRITE | ParcelFileDescriptor.MODE_CREATE);
        adapter.onWrite(new PageRange[] {new PageRange(1, 1)}, subsetOutput, null, subset);
        subsetOutput.close();
        if (subset.failure == null) {
            throw new IllegalStateException("a subset page range was silently accepted");
        }
        outputFile.delete();
        output = ParcelFileDescriptor.open(
                outputFile,
                ParcelFileDescriptor.MODE_READ_WRITE | ParcelFileDescriptor.MODE_CREATE);
        WriteResult write = new WriteResult();
        adapter.onWrite(new PageRange[] {PageRange.ALL_PAGES}, output, null, write);
        output.close();
        if (write.failure != null) {
            throw new IllegalStateException("write failed: " + write.failure);
        }
        if (!write.finished) {
            throw new IllegalStateException("the adapter did not finish the write");
        }
        byte[] written = Files.readAllBytes(outputFile.toPath());
        if (!Arrays.equals(input, written)) {
            throw new IllegalStateException("the adapter changed the PDF bytes");
        }
        System.out.println("adapter wrote " + written.length + " unchanged PDF bytes");
    }
}
