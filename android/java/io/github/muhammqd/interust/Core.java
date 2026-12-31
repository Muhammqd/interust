package io.github.muhammqd.interust;

/** The way into the Rust part (../src/lib.rs), where the browser itself is. */
final class Core {
    static {
        System.loadLibrary("interust");
    }

    private Core() {}

    /** Something happened (JSON); the answer says what to do. */
    static native byte[] event(byte[] json);

    /** What is to be painted, see pen.rs. */
    static native byte[] draw();

    /** The file with passwords that the user has chosen; answers like `event`. */
    static native byte[] hand(byte[] raw);

    /** Called from the Rust part, which keeps the passwords and has no way to lock them itself. */
    @SuppressWarnings("unused")
    static byte[] shut(byte[] plain) {
        return Safe.shut(plain);
    }

    @SuppressWarnings("unused")
    static byte[] open(byte[] shut) {
        return Safe.open(shut);
    }

    /** Gives freed memory back to Android. */
    static native void purge();

    /** Is this address an ad or a tracker that the page may not load? Called from the threads of the pages. */
    static native boolean stops(byte[] url, byte[] page);
}
