package android.print;

/** Test callbacks for the adapter proof. This file is never packaged with the app. */
public final class AdapterTestCallbacks {
    private AdapterTestCallbacks() {}

    public static final class LayoutResult extends PrintDocumentAdapter.LayoutResultCallback {
        public String failure;
        public int pageCount = -1;

        @Override
        public void onLayoutFinished(PrintDocumentInfo info, boolean changed) {
            pageCount = info.getPageCount();
        }

        @Override
        public void onLayoutFailed(CharSequence error) {
            failure = String.valueOf(error);
        }
    }

    public static final class WriteResult extends PrintDocumentAdapter.WriteResultCallback {
        public boolean finished;
        public String failure;

        @Override
        public void onWriteFinished(PageRange[] pages) {
            finished = true;
        }

        @Override
        public void onWriteFailed(CharSequence error) {
            failure = String.valueOf(error);
        }
    }
}
