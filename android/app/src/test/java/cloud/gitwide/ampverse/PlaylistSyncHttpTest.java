package cloud.gitwide.ampverse;

import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.util.concurrent.*;
import org.junit.Test;
import static org.junit.Assert.*;

public class PlaylistSyncHttpTest {
    private String failedSnapshot(int status, String body) throws Exception {
        try (ServerSocket listener = new ServerSocket(0, 1, InetAddress.getLoopbackAddress())) {
            ExecutorService worker = Executors.newSingleThreadExecutor();
            try {
                Future<?> served = worker.submit(() -> {
                    try (Socket socket = listener.accept()) {
                        BufferedReader in = new BufferedReader(new InputStreamReader(socket.getInputStream(), StandardCharsets.UTF_8));
                        String line;
                        while ((line = in.readLine()) != null && !line.isEmpty()) {}
                        byte[] bytes = body.getBytes(StandardCharsets.UTF_8);
                        OutputStream out = socket.getOutputStream();
                        out.write(("HTTP/1.1 " + status + " Error\r\nContent-Type: application/json\r\nContent-Length: " + bytes.length + "\r\nConnection: close\r\n\r\n").getBytes(StandardCharsets.US_ASCII));
                        out.write(bytes); out.flush();
                    } catch (IOException e) { throw new UncheckedIOException(e); }
                });
                String message;
                try {
                    new PlaylistSyncHttp("http://127.0.0.1:" + listener.getLocalPort(), "", "old-server", "library").snapshot();
                    throw new AssertionError("Failed request must not return a snapshot");
                } catch (IOException e) { message = e.getMessage(); }
                served.get(5, TimeUnit.SECONDS);
                return message;
            } finally { worker.shutdownNow(); }
        }
    }
    @Test public void stalePairingHasReconnectInstructionsInsteadOfPrivateCodeDemand() throws Exception {
        String message = failedSnapshot(403, "{\"code\":\"playlist_binding_changed\"}");
        assertTrue(message.contains("pairing changed"));
        assertTrue(message.contains("enable playlist sync again"));
        assertTrue(message.contains("Local edits are retained"));
        assertFalse(message.contains("private access code"));
    }
    @Test public void accessDenialAndServiceFailureRemainDistinct() throws Exception {
        assertTrue(failedSnapshot(403, "{\"code\":\"playlist_access_denied\"}").contains("access denied"));
        assertTrue(failedSnapshot(503, "{}").contains("HTTP 503"));
    }
}
