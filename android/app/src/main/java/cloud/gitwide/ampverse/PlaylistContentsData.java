package cloud.gitwide.ampverse;

import java.io.IOException;
import java.net.URLEncoder;
import java.util.*;
import org.json.*;

/** Editor metadata only: never a playable queue or a source of playback credentials. */
final class PlaylistContentsData {
    private PlaylistContentsData() {}
    static final int MAX_ROWS = 20000;
    static final int MAX_BYTES = 16 * 1024 * 1024;

    static JSONObject fetch(PlaylistSyncPlayback.Source source, PlaylistSyncPlayback.Current selected,
            String server, String library, JSONObject envelope) throws Exception {
        requireCurrent(selected);
        identity(source.get("/api/status"), server, library);
        requireCurrent(selected);
        JSONObject data = source.get("/api/player/playlist/contents?library_id=" + URLEncoder.encode(library, "UTF-8")
                + "&playlist_id=" + URLEncoder.encode(envelope.getString("document_id"), "UTF-8"));
        requireCurrent(selected);
        identity(source.get("/api/status"), server, library);
        requireCurrent(selected);
        return validate(data, server, library, envelope);
    }

    private static void requireCurrent(PlaylistSyncPlayback.Current selected) throws Exception {
        if (!selected.selected()) throw new IOException("Selected server changed; reopen the song list");
    }
    private static void identity(JSONObject status, String server, String library) throws Exception {
        if (!server.equals(status.optString("server_id")) || !library.equals(status.optString("library_id")))
            throw new IOException("Server Library changed; reconnect before opening the song list");
        if (!"ready".equals(status.optString("catalog_state", "ready")))
            throw new IOException("Server Library is still loading; try again when ready");
        JSONObject capabilities = status.optJSONObject("capabilities");
        if (capabilities == null || capabilities.optInt("playlist_contents") != 1)
            throw new IOException("Update the selected server to see every song and its checkbox");
    }

    static JSONObject validate(JSONObject data, String server, String library, JSONObject envelope) throws JSONException {
        if (data.toString().getBytes(java.nio.charset.StandardCharsets.UTF_8).length > MAX_BYTES)
            throw new JSONException("Song list exceeds the phone metadata limit");
        if (data.optInt("contents_version") != 1 || !"playlist_contents".equals(data.optString("selection_mode"))
                || !server.equals(data.optString("server_id")) || !library.equals(data.optString("library_id"))
                || !envelope.getString("document_id").equals(data.optString("playlist_id"))
                || !envelope.getString("kind").equals(data.optString("kind")))
            throw new JSONException("Song list identity or format changed; reopen the playlist");
        JSONArray rows = data.getJSONArray("tracks");
        if (rows.length() > MAX_ROWS || data.getInt("unavailable") < 0)
            throw new JSONException("Song list exceeds the phone row limit");
        for (int index = 0; index < rows.length(); index++) {
            JSONObject row = rows.getJSONObject(index), reference = row.getJSONObject("reference");
            if (!library.equals(reference.getString("library_id"))
                    || !reference.getString("track_key").matches("song_[0-9a-f]{64}"))
                throw new JSONException("Song belongs to another Library");
            CastLibraryModel.path(reference.getString("relative_path"));
            row.getString("title");
            row.getBoolean("included");
            if (!row.isNull("duration")) {
                double seconds = row.getDouble("duration");
                if (!Double.isFinite(seconds) || seconds < 0) throw new JSONException("Invalid song length");
            }
        }
        return new JSONObject(data.toString());
    }

    /** Overlay durable phone edits; retain unavailable regular entries in their exact positions. */
    static JSONArray rows(JSONObject metadata, JSONObject document, boolean smart) throws JSONException {
        JSONArray source = metadata.getJSONArray("tracks"), result = new JSONArray();
        if (smart) {
            Set<String> excluded = PlaylistContentsEdits.excludedSet(document);
            for (int index = 0; index < source.length(); index++) {
                JSONObject row = new JSONObject(source.getJSONObject(index).toString());
                row.put("included", !excluded.contains(row.getJSONObject("reference").getString("track_key")));
                result.put(row);
            }
        } else {
            Map<String, JSONObject> known = new LinkedHashMap<>();
            for (int index = 0; index < source.length(); index++) {
                JSONObject row = source.getJSONObject(index);
                known.put(row.getJSONObject("reference").getString("track_key"), row);
            }
            JSONArray entries = document.getJSONArray("tracks");
            if (entries.length() > MAX_ROWS) throw new JSONException("Playlist exceeds the phone row limit");
            for (int index = 0; index < entries.length(); index++) {
                JSONObject reference = entries.getJSONObject(index), found = known.get(reference.getString("track_key"));
                JSONObject row = found == null
                    ? new JSONObject().put("title", title("", reference.optString("relative_path")))
                        .put("artist", "").put("duration", JSONObject.NULL).put("unavailable", true)
                    : new JSONObject(found.toString());
                row.put("reference", new JSONObject(reference.toString())).put("included", true).put("entry_index", index);
                result.put(row);
            }
        }
        return result;
    }

    static String title(String value, String path) {
        String title = value == null ? "" : value.trim();
        if (!title.isEmpty() && !title.equals(path) && !title.startsWith("/") && !(title.length() > 1 && title.charAt(1) == ':')) return title;
        String file = path == null ? "" : path.replace('\\', '/');
        file = file.substring(file.lastIndexOf('/') + 1);
        int dot = file.lastIndexOf('.');
        if (dot > 0) file = file.substring(0, dot);
        return file.isEmpty() ? "Unavailable song" : file;
    }
}
