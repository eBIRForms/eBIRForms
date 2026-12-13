package android.print;

/** Test-only concrete callbacks: their framework constructors are package-private. */
public final class AdapterTestCallbacks {
    private AdapterTestCallbacks() {}

    public static final class LayoutResult extends PrintDocumentAdapter.LayoutResultCallback {
        public String failure;

        @Override
        public void onLayoutFinished(PrintDocumentInfo info, boolean changed) {}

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
