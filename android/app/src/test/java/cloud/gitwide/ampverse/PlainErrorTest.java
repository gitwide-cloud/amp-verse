package cloud.gitwide.ampverse;

import static org.junit.Assert.*;
import org.junit.Test;

public class PlainErrorTest {
    @Test public void unreachableServerNeverShowsTheAddress() {
        java.net.ConnectException raw = new java.net.ConnectException("failed to connect to /192.168.1.178 (port 8787) from /10.0.0.5 (port 41234) after 4000ms");
        assertTrue(PlainError.unreachable(raw));
        assertTrue(PlainError.unreachable(new java.io.IOException("wrapped", raw)));
        assertTrue(PlainError.unreachable(new java.net.SocketTimeoutException("timeout")));
        assertTrue(PlainError.unreachable(new java.net.UnknownHostException("host")));
        assertEquals(PlainError.UNREACHABLE, PlainError.message(raw));
        assertEquals(PlainError.UNREACHABLE, PlainError.message(new java.io.IOException("failed to connect to /192.168.1.178 (port 8787)")));
    }
    @Test public void ownSentencesPassThroughAndTechnicalTextIsReplaced() {
        assertFalse(PlainError.unreachable(new IllegalStateException("Choose a music source first")));
        assertEquals("Choose a music source first", PlainError.message(new IllegalStateException("Choose a music source first")));
        assertEquals(PlainError.GENERIC, PlainError.message(new NullPointerException()));
        assertEquals(PlainError.GENERIC, PlainError.message(new RuntimeException("java.lang.IllegalStateException: closed")));
        assertEquals(PlainError.GENERIC, PlainError.message(new org.json.JSONException("Value <html> of type java.lang.String cannot be converted")));
        assertEquals(PlainError.GENERIC, PlainError.message(new java.io.IOException("unexpected end of stream on http://10.0.2.15:37337/...")));
        assertEquals(PlainError.GENERIC, PlainError.message(new java.io.IOException("EACCES (Permission denied)")));
        assertEquals("Download this playlist first", PlainError.message(new java.util.concurrent.ExecutionException(new java.io.IOException("Download this playlist first"))));
        assertEquals(PlainError.GENERIC, PlainError.message(null));
    }
}
