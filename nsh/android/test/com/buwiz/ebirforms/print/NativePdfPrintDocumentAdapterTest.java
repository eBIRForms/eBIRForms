package com.buwiz.ebirforms.print;

import android.os.ParcelFileDescriptor;
import android.print.PageRange;
import android.print.AdapterTestCallbacks.LayoutResult;
import android.print.AdapterTestCallbacks.WriteResult;
import java.io.File;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.util.Arrays;

/**
 * Emulator proof for the adapter: drives it through the same callbacks the print framework uses.
 *
 * <p>Usage: {@code NativePdfPrintDocumentAdapterTest <input.pdf> <page-count> <work-dir>}. The input is copied to a
 * file in the work dir, as the app writes its cache file; the adapter must stream it unchanged for any page range,
 * report a layout change only once, and delete the file when the print framework finishes with it.
 */
public final class NativePdfPrintDocumentAdapterTest {
    public static void main(String[] args) throws Exception {
        if (args.length != 3) {
            throw new IllegalArgumentException("usage: NativePdfPrintDocumentAdapterTest <input.pdf> <page-count> <work-dir>");
        }
        byte[] input = Files.readAllBytes(new File(args[0]).toPath());
        int pageCount = Integer.parseInt(args[1]);
        File work = new File(args[2]);
        work.mkdirs();
        File cached = new File(work, "print-proof.pdf");
        Files.copy(new File(args[0]).toPath(), cached.toPath(), StandardCopyOption.REPLACE_EXISTING);

        NativePdfPrintDocumentAdapter adapter =
                new NativePdfPrintDocumentAdapter(cached.getAbsolutePath(), "proof.pdf", pageCount);
        check(!adapter.isFinished(), "a new adapter reported finished");

        LayoutResult first = new LayoutResult();
        adapter.onLayout(null, null, null, first, null);
        check(first.failure == null, "layout failed: " + first.failure);
        check(first.pageCount == pageCount, "layout did not report the adapter page count");
        check(Boolean.TRUE.equals(first.changed), "the first layout did not report a change");

        LayoutResult again = new LayoutResult();
        adapter.onLayout(null, null, null, again, null);
        check(Boolean.FALSE.equals(again.changed), "a later layout reported a change to an unchanged PDF");

        writeAndCheck(adapter, new PageRange[] {PageRange.ALL_PAGES}, input, work, "all pages");
        writeAndCheck(adapter, new PageRange[] {new PageRange(0, 0)}, input, work, "first page only");
        if (pageCount > 1) {
            writeAndCheck(adapter, new PageRange[] {new PageRange(pageCount - 1, pageCount - 1)}, input, work, "last page only");
            writeAndCheck(
                    adapter,
                    new PageRange[] {new PageRange(0, 0), new PageRange(pageCount - 1, pageCount - 1)},
                    input,
                    work,
                    "first and last pages");
        }

        adapter.onFinish();
        check(adapter.isFinished(), "onFinish did not mark the adapter finished");
        check(!cached.exists(), "onFinish left the cached PDF behind");

        LayoutResult afterFinish = new LayoutResult();
        adapter.onLayout(null, null, null, afterFinish, null);
        check(afterFinish.failure != null, "layout after the PDF was deleted did not fail");

        System.out.println("adapter proof passed: " + input.length + " bytes, " + pageCount + " pages, every range written whole, file deleted on finish");
    }

    private static void writeAndCheck(
            NativePdfPrintDocumentAdapter adapter, PageRange[] pages, byte[] input, File work, String label) throws Exception {
        File outputFile = new File(work, "written.pdf");
        outputFile.delete();
        ParcelFileDescriptor output = ParcelFileDescriptor.open(
                outputFile, ParcelFileDescriptor.MODE_READ_WRITE | ParcelFileDescriptor.MODE_CREATE);
        WriteResult write = new WriteResult();
        adapter.onWrite(pages, output, null, write);
        output.close();
        check(write.failure == null, label + ": write failed: " + write.failure);
        check(write.finished, label + ": the adapter did not finish the write");
        check(
                write.pages != null && write.pages.length == 1 && PageRange.ALL_PAGES.equals(write.pages[0]),
                label + ": the write did not report ALL_PAGES");
        check(Arrays.equals(input, Files.readAllBytes(outputFile.toPath())), label + ": the adapter changed the PDF bytes");
        outputFile.delete();
        System.out.println(label + ": " + input.length + " bytes written unchanged, reported ALL_PAGES");
    }

    private static void check(boolean condition, String failure) {
        if (!condition) {
            throw new IllegalStateException(failure);
        }
    }
}
