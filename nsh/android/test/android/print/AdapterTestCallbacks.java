package android.print;

/** Test callbacks for the adapter proof. This file is never packaged with the app. */
public final class AdapterTestCallbacks {
    private AdapterTestCallbacks() {}

    public static final class LayoutResult extends PrintDocumentAdapter.LayoutResultCallback {
        public String failure;
        public int pageCount = -1;
        public Boolean changed;

        @Override
        public void onLayoutFinished(PrintDocumentInfo info, boolean changed) {
            pageCount = info.getPageCount();
            this.changed = changed;
        }

        @Override
        public void onLayoutFailed(CharSequence error) {
            failure = String.valueOf(error);
        }
    }

    public static final class WriteResult extends PrintDocumentAdapter.WriteResultCallback {
        public boolean finished;
        public String failure;
        public PageRange[] pages;

        @Override
        public void onWriteFinished(PageRange[] pages) {
            finished = true;
            this.pages = pages;
        }

        @Override
        public void onWriteFailed(CharSequence error) {
            failure = String.valueOf(error);
        }
    }
}
