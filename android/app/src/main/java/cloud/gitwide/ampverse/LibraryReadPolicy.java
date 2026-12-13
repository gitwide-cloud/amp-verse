package cloud.gitwide.ampverse;

import java.net.URI;

/** Existing public read routes never need the host's control password. */
final class LibraryReadPolicy {
    private LibraryReadPolicy() {}
    static boolean anonymous(String method, String resource) {
        if (!("GET".equals(method) || "HEAD".equals(method)) || resource == null) return false;
        final URI uri;
        try { uri = URI.create(resource); }
        catch (IllegalArgumentException invalid) { return false; }
        if (uri.isAbsolute() || uri.getRawAuthority() != null || uri.getRawFragment() != null) return false;
        String path = uri.getRawPath();
        if (path == null) return false;
        switch (path) {
            case "/api/status":
            case "/api/status/events":
            case "/api/playlist":
            case "/api/sync/v1/playlists":
            case "/api/player/audio":
            case "/api/player/metadata":
            case "/api/player/playlist":
            case "/api/player/playlist/contents":
            case "/api/library/playback":
            case "/api/library/content":
            case "/api/library/events":
            case "/api/smart/manifest":
            case "/api/station/playlists":
            case "/api/station/requests":
                return true;
            default:
                return path.matches("/api/smart/tracks/[0-9]+/(audio|basic|metadata|preparation)");
        }
    }
}
