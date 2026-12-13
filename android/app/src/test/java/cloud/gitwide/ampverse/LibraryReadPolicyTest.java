package cloud.gitwide.ampverse;
import org.junit.Test;
import static org.junit.Assert.*;
public class LibraryReadPolicyTest {
    @Test public void publicReadsDoNotRequireControlCredentials() {
        for(String path:new String[]{"/api/status","/api/playlist","/api/sync/v1/playlists","/api/player/audio?library_id=one&path=Album%2Fsong.mp3","/api/player/playlist","/api/player/playlist/contents","/api/player/metadata","/api/library/playback","/api/library/content","/api/library/events","/api/smart/manifest","/api/smart/tracks/42/audio","/api/smart/tracks/42/preparation","/api/station/playlists","/api/station/requests"}) {
            assertTrue(path,LibraryReadPolicy.anonymous("GET",path));
            assertTrue(path,LibraryReadPolicy.anonymous("HEAD",path));
        }
    }
    @Test public void writesKeepControlAuthorization() {
        for(String path:new String[]{"/api/status","/api/library/playback","/api/library/content","/api/player/play","/api/sync/v1/playlist-operations","/api/station/requests"})
            assertFalse(path,LibraryReadPolicy.anonymous("POST",path));
    }
    @Test public void administrativeAndUnknownReadsKeepExistingPolicy() {
        for(String path:new String[]{"/api/studio/tracks","/api/update","/api/player/queue","/api/smart/enable","/api/unknown"})
            assertFalse(path,LibraryReadPolicy.anonymous("GET",path));
    }
    @Test public void classifierUsesAnExactLocalResourcePath() {
        for(String path:new String[]{"https://example.invalid/api/status","//example.invalid/api/status","/api/status#fragment","/api/status/extra","/api/smart/tracks/one/audio","/api/%73tatus"})
            assertFalse(path,LibraryReadPolicy.anonymous("GET",path));
        assertFalse(LibraryReadPolicy.anonymous("GET",null));
    }
}
