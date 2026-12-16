package com.buwiz.ebirforms.print;

import android.os.Bundle;
import android.os.CancellationSignal;
import android.os.ParcelFileDescriptor;
import android.print.PageRange;
import android.print.PrintAttributes;
import android.print.PrintDocumentAdapter;
import android.print.PrintDocumentInfo;

import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;

/**
 * A print adapter that hands Android's print framework the PDF eBIRForms already rendered natively.
 *
 * <p>The PDF lives in a private cache file, streamed to the spooler on each write and deleted when the print framework
 * finishes with the adapter. The document never changes after it is made, so only the first layout reports a change.
 * Every write sends the whole document and reports {@link PageRange#ALL_PAGES}: the spooler keeps the pages the person
 * chose from it.
 */
public final class NativePdfPrintDocumentAdapter extends PrintDocumentAdapter {
    private static final int CHUNK = 64 * 1024;

    private final File pdf;
    private final String documentName;
    private final int pageCount;
    private boolean laidOut;
    private volatile boolean finished;

    public NativePdfPrintDocumentAdapter(String pdfPath, String documentName, int pageCount) {
        this.pdf = new File(pdfPath);
        this.documentName = documentName;
        this.pageCount = pageCount;
    }

    /** Whether the print framework has finished with this adapter: the person printed, cancelled, or the job failed. */
    public boolean isFinished() {
        return finished;
    }

    @Override
    public void onLayout(
            PrintAttributes oldAttributes,
            PrintAttributes newAttributes,
            CancellationSignal cancellationSignal,
            LayoutResultCallback callback,
            Bundle extras) {
        if (cancellationSignal != null && cancellationSignal.isCanceled()) {
            callback.onLayoutCancelled();
            return;
        }
        if (pageCount <= 0 || !pdf.isFile() || pdf.length() == 0) {
            callback.onLayoutFailed("The PDF is empty.");
            return;
        }
        PrintDocumentInfo info = new PrintDocumentInfo.Builder(documentName)
                .setContentType(PrintDocumentInfo.CONTENT_TYPE_DOCUMENT)
                .setPageCount(pageCount)
                .build();
        boolean changed = !laidOut;
        laidOut = true;
        callback.onLayoutFinished(info, changed);
    }

    @Override
    public void onWrite(
            PageRange[] pages,
            ParcelFileDescriptor destination,
            CancellationSignal cancellationSignal,
            WriteResultCallback callback) {
        if (cancellationSignal != null && cancellationSignal.isCanceled()) {
            callback.onWriteCancelled();
            return;
        }
        byte[] buffer = new byte[CHUNK];
        try (FileInputStream input = new FileInputStream(pdf)) {
            // The destination descriptor belongs to the print framework, which closes it: the stream over it is flushed,
            // never closed.
            FileOutputStream output = new FileOutputStream(destination.getFileDescriptor());
            int count;
            while ((count = input.read(buffer)) != -1) {
                if (cancellationSignal != null && cancellationSignal.isCanceled()) {
                    callback.onWriteCancelled();
                    return;
                }
                output.write(buffer, 0, count);
            }
            output.flush();
        } catch (IOException error) {
            callback.onWriteFailed(error.getMessage());
            return;
        }
        if (cancellationSignal != null && cancellationSignal.isCanceled()) {
            callback.onWriteCancelled();
            return;
        }
        callback.onWriteFinished(new PageRange[] {PageRange.ALL_PAGES});
    }

    @Override
    public void onFinish() {
        finished = true;
        pdf.delete();
    }
}
