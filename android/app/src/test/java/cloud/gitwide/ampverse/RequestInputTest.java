package cloud.gitwide.ampverse;

import java.io.ByteArrayInputStream;
import java.io.InputStream;
import java.net.Socket;
import java.net.SocketTimeoutException;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicLong;
import org.junit.Test;
import static org.junit.Assert.*;

public class RequestInputTest {
    private static final class MemorySocket extends Socket {
        final InputStream input = new ByteArrayInputStream(new byte[] {1, 2, 3});
        int timeout;
        @Override public InputStream getInputStream() { return input; }
        @Override public void setSoTimeout(int value) { timeout = value; }
    }

    @Test public void eachReadUsesRemainingTotalBudget() throws Exception {
        AtomicLong clock = new AtomicLong(0);
        MemorySocket socket = new MemorySocket();
        RequestInput input = new RequestInput(socket, TimeUnit.MILLISECONDS.toNanos(3500), clock::get);
        assertEquals(1, input.read());
        assertEquals(3500, socket.timeout);
        clock.set(TimeUnit.MILLISECONDS.toNanos(3000));
        assertEquals(2, input.read());
        assertEquals(500, socket.timeout);
        clock.set(TimeUnit.MILLISECONDS.toNanos(3500));
        assertThrows(SocketTimeoutException.class, input::read);
        assertEquals(1, socket.input.available());
    }

    @Test public void expiredQueueEntryNeverReadsRequest() throws Exception {
        MemorySocket socket = new MemorySocket();
        RequestInput input = new RequestInput(socket, 1, () -> 2);
        assertThrows(SocketTimeoutException.class, () -> input.read(new byte[4]));
        assertEquals(3, socket.input.available());
    }

    @Test public void fractionalMillisNeverBecomeInfiniteTimeout() throws Exception {
        MemorySocket socket = new MemorySocket();
        RequestInput input = new RequestInput(socket, 1, () -> 0);
        assertEquals(1, input.read(new byte[1], 0, 1));
        assertEquals(1, socket.timeout);
    }

    @Test public void ordinaryBulkReadPreservesBytes() throws Exception {
        MemorySocket socket = new MemorySocket();
        RequestInput input = new RequestInput(socket, TimeUnit.SECONDS.toNanos(1), () -> 0);
        byte[] bytes = new byte[3];
        assertEquals(3, input.read(bytes));
        assertArrayEquals(new byte[] {1, 2, 3}, bytes);
    }
}
