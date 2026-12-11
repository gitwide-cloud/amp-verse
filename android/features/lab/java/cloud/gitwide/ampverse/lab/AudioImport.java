package cloud.gitwide.ampverse.lab;

import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.util.function.BooleanSupplier;

/** Editing-copy admission; callers own and remove their unpublished temporary file. */
final class AudioImport {
    static final long MAX_BYTES = 1024L * 1024 * 1024;

    static void copy(InputStream input, OutputStream output, long limit, BooleanSupplier cancelled)
            throws IOException {
        if (limit < 0) throw new IllegalArgumentException("Invalid import limit");
        byte[] buffer = new byte[65536];
        long total = 0;
        while (true) {
            if (cancelled.getAsBoolean() || Thread.currentThread().isInterrupted())
                throw new IOException("Audio import cancelled; existing edit kept");
            int count = input.read(buffer);
            if (count < 0) return;
            if (count == 0) throw new IOException("Audio source stopped providing data");
            if (count > limit - total)
                throw new IOException("Source exceeds the 1 GB mobile import limit");
            if (cancelled.getAsBoolean() || Thread.currentThread().isInterrupted())
                throw new IOException("Audio import cancelled; existing edit kept");
            output.write(buffer, 0, count);
            total += count;
        }
    }
}
