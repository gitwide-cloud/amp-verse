package cloud.gitwide.ampverse.lab;

import java.io.*;
import java.util.concurrent.atomic.AtomicBoolean;
import org.junit.Test;
import static org.junit.Assert.*;

public class AudioImportTest {
    @Test public void exactLimitIsCopied() throws Exception {
        var out = new ByteArrayOutputStream();
        AudioImport.copy(new ByteArrayInputStream(new byte[] {1, 2, 3}), out, 3, () -> false);
        assertArrayEquals(new byte[] {1, 2, 3}, out.toByteArray());
    }
    @Test public void excessInputIsNotWritten() {
        var out = new ByteArrayOutputStream();
        assertThrows(IOException.class, () -> AudioImport.copy(
            new ByteArrayInputStream(new byte[] {1, 2, 3}), out, 2, () -> false));
        assertEquals(0, out.size());
    }
    @Test public void cancelledImportReadsNothing() {
        var in = new ByteArrayInputStream(new byte[] {1});
        assertThrows(IOException.class, () -> AudioImport.copy(in, new ByteArrayOutputStream(), 1, () -> true));
        assertEquals(1, in.available());
    }
    @Test public void cancellationAfterReadWritesNothing() {
        AtomicBoolean cancelled = new AtomicBoolean();
        InputStream in = new ByteArrayInputStream(new byte[] {1}) {
            @Override public synchronized int read(byte[] bytes, int off, int count) {
                int read = super.read(bytes, off, count);
                cancelled.set(true);
                return read;
            }
        };
        var out = new ByteArrayOutputStream();
        assertThrows(IOException.class, () -> AudioImport.copy(in, out, 1, cancelled::get));
        assertEquals(0, out.size());
    }
    @Test public void cancellationAtEofIsStillReported() {
        AtomicBoolean cancelled = new AtomicBoolean();
        InputStream in = new InputStream() {
            @Override public int read() { return -1; }
            @Override public int read(byte[] bytes, int off, int length) {
                cancelled.set(true);
                return -1;
            }
        };
        assertThrows(IOException.class, () -> AudioImport.copy(in, new ByteArrayOutputStream(), 1, cancelled::get));
    }
    @Test public void invalidZeroProgressSourceIsRejected() {
        InputStream in = new InputStream() {
            @Override public int read() { return 0; }
            @Override public int read(byte[] bytes, int off, int length) { return 0; }
        };
        assertThrows(IOException.class, () -> AudioImport.copy(in, new ByteArrayOutputStream(), 1, () -> false));
    }
}
