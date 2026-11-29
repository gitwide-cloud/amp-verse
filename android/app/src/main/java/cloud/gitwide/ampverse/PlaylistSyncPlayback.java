package cloud.gitwide.ampverse;

import java.io.IOException;
import java.net.URLEncoder;
import org.json.JSONObject;

/** Resolve a saved server list without publishing edits or changing the server's player. */
final class PlaylistSyncPlayback {
    interface Source { JSONObject get(String path) throws Exception; }
    interface Current { boolean selected() throws Exception; }
    private static void current(Current current) throws Exception {
        if (!current.selected()) throw new IOException("Selected server changed; reopen the playlist before playing");
    }
    private static void identity(JSONObject status, String server, String library) throws Exception {
        if(status.has("catalog_state")&&!"ready".equals(status.optString("catalog_state")))throw new IOException("Server Library is loading. Try again when it is ready; current playback was kept.");
        if (!server.equals(status.optString("server_id")) || !library.equals(status.optString("library_id")))
            throw new IOException("Server pairing changed; reconnect before playing this playlist");
        JSONObject caps = status.optJSONObject("capabilities");
        if (caps == null || !"library_path_v1".equals(caps.optString("playlist_snapshot"))
                || !"library_path_v1".equals(caps.optString("private_audio")))
            throw new IOException("Update the selected server to stream saved playlists");
    }
    static CastLibraryModel.Snapshot resolve(Source source, Current selected, String server, String library, JSONObject envelope) throws Exception {
        current(selected);
        identity(source.get("/api/status"), server, library);
        current(selected);
        JSONObject data = source.get("/api/player/playlist?library_id=" + URLEncoder.encode(library, "UTF-8")
                + "&playlist_id=" + URLEncoder.encode(envelope.getString("document_id"), "UTF-8"));
        current(selected);
        identity(source.get("/api/status"), server, library);
        current(selected);
        CastLibraryModel.Snapshot result = CastLibraryModel.savedSnapshot(library, envelope, data);
        if (result.paths.length() == 0)
            throw new IOException("No available songs in this saved server playlist. Current playback was kept.");
        return result;
    }
}
