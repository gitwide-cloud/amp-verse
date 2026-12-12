package cloud.gitwide.ampverse;

/** Turns errors into short sentences people can act on, without addresses, ports or class names. */
final class PlainError {
    private PlainError() {}
    static final String AWAY = "You're away from the server. Download this playlist on your home network to play it anywhere.";
    static final String UNREACHABLE = "Can't reach the server. Check that you're on your home network.";
    static final String GENERIC = "Something went wrong. Please try again.";

    /** True when the server could not be reached at all, as opposed to answering with an error. */
    static boolean unreachable(Throwable error) {
        for (Throwable t = error; t != null; t = t.getCause()) {
            if (t instanceof java.net.ConnectException || t instanceof java.net.NoRouteToHostException
                    || t instanceof java.net.SocketTimeoutException || t instanceof java.net.UnknownHostException
                    || t instanceof java.net.PortUnreachableException || t instanceof java.io.InterruptedIOException && !(t instanceof java.nio.channels.ClosedByInterruptException)) return true;
            String text = t.getMessage();
            if (text != null && (text.startsWith("failed to connect") || text.contains("Network is unreachable")
                    || text.contains("ECONNREFUSED") || text.contains("EHOSTUNREACH") || text.contains("ENETUNREACH"))) return true;
        }
        return false;
    }

    static String message(Throwable error) {
        if (error == null) return GENERIC;
        if (unreachable(error)) return UNREACHABLE;
        Throwable t = error;
        while ((t instanceof java.util.concurrent.ExecutionException || t.getMessage() == null) && t.getCause() != null) t = t.getCause();
        String text = t.getMessage();
        return readable(text) ? text : GENERIC;
    }

    /** Our own messages are sentences; system ones carry addresses, class names or codes. */
    static boolean readable(String text) {
        if (text == null) return false;
        String s = text.trim();
        if (s.isEmpty() || s.length() > 240) return false;
        if (s.matches("(?s).*\\b\\d{1,3}(\\.\\d{1,3}){3}\\b.*") || s.contains("://") || s.contains("Exception")
                || s.matches("(?s).*\\b(java|javax|android|okhttp3|org)\\.[a-z].*") || s.matches("(?s).*\\bE[A-Z]{4,}\\b.*")
                || s.matches("(?s).*[{}\\[\\]<>].*") || s.matches("(?s).*\\bport \\d+.*") || s.startsWith("HTTP ")) return false;
        return Character.isUpperCase(s.charAt(0));
    }
}
