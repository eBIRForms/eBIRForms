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

    public NativePdfPrintDocumentAdapter(byte[] pdfBytes, String documentName) {
        this.pdfBytes = pdfBytes;
        this.documentName = documentName;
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
                .setPageCount(PrintDocumentInfo.PAGE_COUNT_UNKNOWN)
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
        try (FileOutputStream output = new FileOutputStream(destination.getFileDescriptor())) {
            output.write(pdfBytes);
            output.flush();
            callback.onWriteFinished(new PageRange[]{PageRange.ALL_PAGES});
        } catch (IOException error) {
            callback.onWriteFailed(error.getMessage());
        }
    }
}
