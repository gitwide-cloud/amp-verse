package cloud.gitwide.ampverse;

import java.util.Collections;
import java.util.Set;
import org.json.JSONArray;
import org.junit.Test;
import static org.junit.Assert.assertEquals;

public class OfflineSongSelectionTest {
    @Test public void skippingASongKeepsPlaylistOrderAndTheFullSourceList() throws Exception {
        JSONArray paths = new JSONArray().put("a.wav").put("b.wav").put("a.wav").put("b.wav");
        String full = paths.toString();
        Set<String> skipped = Collections.singleton(PlaylistSyncModel.trackKey("b.wav"));
        assertEquals("[\"a.wav\",\"a.wav\"]", OfflineSongSelection.downloadPaths(paths, skipped).toString());
        assertEquals(full, paths.toString());
        assertEquals(full, OfflineSongSelection.downloadPaths(paths, Collections.emptySet()).toString());
    }
}
