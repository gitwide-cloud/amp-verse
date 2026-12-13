package cloud.gitwide.ampverse;

import java.io.FilterInputStream;
import java.io.IOException;
import java.net.Socket;
import java.net.SocketTimeoutException;
import java.util.concurrent.TimeUnit;
import java.util.function.LongSupplier;

/** Bounds total request-read time, including time spent waiting for a worker. */
final class RequestInput extends FilterInputStream {
    private final Socket socket;
    private final long deadline;
    private final LongSupplier clock;

    RequestInput(Socket socket, long deadline) throws IOException {
        this(socket, deadline, System::nanoTime);
    }

    RequestInput(Socket socket, long deadline, LongSupplier clock) throws IOException {
        super(socket.getInputStream());
        this.socket = socket;
        this.deadline = deadline;
        this.clock = clock;
    }

    private void beforeRead() throws IOException {
        long remaining = deadline - clock.getAsLong();
        if (remaining <= 0) throw new SocketTimeoutException("Request read expired");
        long millis = TimeUnit.NANOSECONDS.toMillis(remaining);
        if (remaining % TimeUnit.MILLISECONDS.toNanos(1) != 0) millis++;
        socket.setSoTimeout((int) Math.min(Integer.MAX_VALUE, Math.max(1, millis)));
    }

    @Override public int read() throws IOException {
        beforeRead();
        return in.read();
    }

    @Override public int read(byte[] bytes, int offset, int length) throws IOException {
        if (length == 0) return in.read(bytes, offset, length);
        beforeRead();
        return in.read(bytes, offset, length);
    }
}
