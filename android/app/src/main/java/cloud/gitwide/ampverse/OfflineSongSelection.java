package cloud.gitwide.ampverse;

import java.util.Set;
import org.json.JSONArray;
import org.json.JSONException;

/** Applies a local storage preference to a copy of the ordered server paths. */
final class OfflineSongSelection {
    private OfflineSongSelection() {}

    static JSONArray downloadPaths(JSONArray paths, Set<String> skipped) throws JSONException {
        JSONArray selected = new JSONArray();
        for (int index = 0; index < paths.length(); index++) {
            String path = paths.getString(index);
            if (!skipped.contains(PlaylistSyncModel.trackKey(path))) selected.put(path);
        }
        return selected;
    }
}
