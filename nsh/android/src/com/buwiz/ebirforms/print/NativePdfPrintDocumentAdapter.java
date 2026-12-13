package com.buwiz.ebirforms.print;

import android.os.Bundle;
import android.os.CancellationSignal;
import android.os.ParcelFileDescriptor;
import android.print.PageRange;
import android.print.PrintAttributes;
import android.print.PrintDocumentAdapter;
import android.print.PrintDocumentInfo;

import java.io.FileOutputStream;
import java.io.IOException;

/** A print adapter that hands Android's print framework the PDF eBIRForms already rendered natively. */
public final class NativePdfPrintDocumentAdapter extends PrintDocumentAdapter {
    private final byte[] pdfBytes;
    private final String documentName;
    private final int pageCount;

    public NativePdfPrintDocumentAdapter(byte[] pdfBytes, String documentName, int pageCount) {
        this.pdfBytes = pdfBytes;
        this.documentName = documentName;
        this.pageCount = pageCount;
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
        if (pdfBytes == null || pdfBytes.length == 0) {
            callback.onLayoutFailed("The PDF is empty.");
            return;
        }
        PrintDocumentInfo info = new PrintDocumentInfo.Builder(documentName)
                .setContentType(PrintDocumentInfo.CONTENT_TYPE_DOCUMENT)
                .setPageCount(pageCount)
                .build();
        callback.onLayoutFinished(info, true);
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
        boolean coversEveryPage = false;
        if (pages != null) {
            for (PageRange range : pages) {
                if (range != null && range.getStart() <= 0 && range.getEnd() >= pageCount - 1) {
                    coversEveryPage = true;
                    break;
                }
            }
        }
        if (!coversEveryPage) {
            callback.onWriteFailed("A page range needs the PDF re-rendered for those pages.");
            return;
        }
        try {
            FileOutputStream output = new FileOutputStream(destination.getFileDescriptor());
            int offset = 0;
            while (offset < pdfBytes.length) {
                if (cancellationSignal != null && cancellationSignal.isCanceled()) {
                    callback.onWriteCancelled();
                    return;
                }
                int count = Math.min(64 * 1024, pdfBytes.length - offset);
                output.write(pdfBytes, offset, count);
                offset += count;
            }
            output.flush();
            if (cancellationSignal != null && cancellationSignal.isCanceled()) {
                callback.onWriteCancelled();
                return;
            }
            callback.onWriteFinished(new PageRange[]{PageRange.ALL_PAGES});
        } catch (IOException error) {
            callback.onWriteFailed(error.getMessage());
        }
    }
}
