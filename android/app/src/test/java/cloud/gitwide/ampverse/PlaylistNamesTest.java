package cloud.gitwide.ampverse;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;

import java.util.Arrays;
import java.util.Map;
import org.json.JSONObject;
import org.junit.Test;

public class PlaylistNamesTest {
    @Test public void findsTheSameVersionThenTheOriginal() throws Exception {
        String[][] phone = {
            {"Daft Punk", "One More Time"},
            {"Daft Punk feat. Romanthony", "One More Time (Official Music Video)"},
            {"Other", "One More Time (Live)"},
        };
        Map<String, String[]> index = PlaylistNames.index(Arrays.asList(phone), s -> s);
        JSONObject video = new JSONObject().put("artist", "Daft Punk").put("title", "One More Time").put("version", "Music video");
        assertEquals("One More Time (Official Music Video)", PlaylistNames.find(index, video)[1]);
        JSONObject live = new JSONObject().put("artist", "Daft Punk").put("title", "One More Time").put("version", "Live");
        assertEquals("One More Time", PlaylistNames.find(index, live)[1]);
        assertNull(PlaylistNames.find(index, new JSONObject().put("artist", "Nobody").put("title", "One More Time")));
        assertEquals("", PlaylistNames.version("Delivery Man"));
        assertEquals("Live", PlaylistNames.version("Song - Live at Wembley"));
        assertEquals("Song", PlaylistNames.base("Song - Live at Wembley"));
    }
}
