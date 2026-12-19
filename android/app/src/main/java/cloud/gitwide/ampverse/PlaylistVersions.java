package cloud.gitwide.ampverse;

import android.app.Activity;
import android.widget.Toast;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.Proxy;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.TimeUnit;
import okhttp3.HttpUrl;
import okhttp3.MediaType;
import okhttp3.OkHttpClient;
import okhttp3.Request;
import okhttp3.RequestBody;
import okhttp3.Response;
import org.json.JSONArray;
import org.json.JSONObject;

/**
 * Switch a server playlist entry to another version of its song (Live, Music
 * video, Remix…). The server's engine does the switch. Versions the Library
 * doesn't have are shown in red; picking one keeps the current song, remembers
 * the wanted version, and sends a search to the Downloader on the PC.
 */
final class PlaylistVersions {
    private PlaylistVersions() {}

    /** Lets the person pick an entry of a server playlist, then its version. */
    static void pickSong(Activity a, JSONObject list, Runnable changed) {
        try {
            JSONObject envelope = list.getJSONObject("_sync_envelope");
            JSONArray tracks = envelope.getJSONObject("document").getJSONArray("tracks");
            List<String> paths = new ArrayList<>();
            List<CharSequence> labels = new ArrayList<>();
            for (int i = 0; i < tracks.length(); i++) {
                String path = tracks.getJSONObject(i).optString("relative_path");
                if (path.isEmpty() || paths.contains(path)) continue;
                paths.add(path);
                labels.add(PlaylistContentsData.title("", path));
            }
            if (paths.isEmpty()) throw new IOException("This playlist has no songs yet");
            String id = envelope.getString("document_id");
            new Thread(() -> {
                // Notes for entries waiting for a version, when the server knows them.
                java.util.Map<String, String> notes = new java.util.HashMap<>();
                try {
                    JSONArray wanted = call(a, list, "GET", "/api/library/playlists/" + encode(id) + "/wanted", null, null).optJSONArray("entries");
                    for (int i = 0; wanted != null && i < wanted.length(); i++) {
                        JSONObject w = wanted.optJSONObject(i);
                        notes.put(w.optString("path"), w.optBoolean("ready") ? "Wanted " + w.optString("label") + " is ready · tap to switch" : "Waiting for " + w.optString("label"));
                    }
                } catch (Exception ignored) { /* Older server: no notes. */ }
                a.runOnUiThread(() -> {
                    List<MenuSheet.Item> items = new ArrayList<>();
                    for (int i = 0; i < paths.size(); i++) {
                        MenuSheet.Item item = new MenuSheet.Item(String.valueOf(labels.get(i)));
                        String note = notes.get(paths.get(i));
                        if (note != null) item.hint(note);
                        items.add(item);
                    }
                    MenuSheet.show(a, "Switch a song's version", notes.isEmpty() ? "" : notes.size() + " waiting for another version", 0, items, (d, n) -> show(a, list, paths.get(n), changed));
                });
            }, "playlist-wanted").start();
        } catch (Exception e) {
            Toast.makeText(a, PlainError.message(e), Toast.LENGTH_LONG).show();
        }
    }

    /** Fetches the versions of the song at {@code path} and shows them. */
    static void show(Activity a, JSONObject list, String path, Runnable changed) {
        new Thread(() -> {
            try {
                String id = list.getJSONObject("_sync_envelope").getString("document_id");
                JSONObject reply = call(a, list, "GET", "/api/library/versions", "path=" + encode(path) + "&playlist=" + encode(id), null);
                a.runOnUiThread(() -> sheet(a, list, id, path, reply, changed));
            } catch (Exception e) {
                a.runOnUiThread(() -> Toast.makeText(a, PlainError.message(e), Toast.LENGTH_LONG).show());
            }
        }, "playlist-versions").start();
    }

    private static void sheet(Activity a, JSONObject list, String id, String path, JSONObject reply, Runnable changed) {
        JSONObject song = reply.optJSONObject("song");
        JSONArray options = reply.optJSONArray("options");
        if (song == null || options == null) return;
        List<MenuSheet.Item> items = new ArrayList<>();
        for (int i = 0; i < options.length(); i++) {
            JSONObject o = options.optJSONObject(i);
            boolean available = o.optBoolean("available"), current = o.optBoolean("current") && available;
            String label = o.optString("label") + (current ? " · playing now" : "") + (o.optBoolean("wanted") ? " · wanted" : "");
            MenuSheet.Item item = new MenuSheet.Item(label).hint(available ? "In the Library" : "Missing · send to the Downloader");
            if (!available) item.danger();
            item.enabled(!current, "This entry already plays it");
            items.add(item);
        }
        String subtitle = song.optString("artist") + " · red ones are missing";
        MenuSheet.show(a, song.optString("title", "Song") + " · versions", subtitle, 0, items, (d, n) -> {
            JSONObject o = options.optJSONObject(n);
            new Thread(() -> {
                try {
                    JSONObject body = new JSONObject().put("path", path).put("version", o.optString("version"));
                    JSONObject done = call(a, list, "POST", "/api/library/playlists/" + encode(id) + "/version", null, body);
                    String text = "now".equals(done.optString("result"))
                            ? "Switched to " + o.optString("label") + ". The playlist updates on the next sync."
                            : o.optString("label") + " isn't in the Library yet. Sent to the Downloader: “" + done.optJSONObject("request").optString("search") + "”. The playlist keeps the current version until it's imported.";
                    PlaylistSync.wake(a);
                    a.runOnUiThread(() -> {
                        Toast.makeText(a, text, Toast.LENGTH_LONG).show();
                        if (changed != null) changed.run();
                    });
                } catch (Exception e) {
                    a.runOnUiThread(() -> Toast.makeText(a, PlainError.message(e), Toast.LENGTH_LONG).show());
                }
            }, "playlist-version-switch").start();
        });
    }

    private static String encode(String value) {
        try { return java.net.URLEncoder.encode(value, "UTF-8").replace("+", "%20"); } catch (Exception e) { return ""; }
    }

    /** A signed request to the playlist's own server; JSON reply. */
    private static JSONObject call(Activity a, JSONObject list, String method, String path, String query, JSONObject body) throws Exception {
        JSONObject access = PlaylistSync.access(a, list);
        HttpUrl origin = HttpUrl.get(access.getString("base"));
        if (!origin.username().isEmpty() || !origin.password().isEmpty() || !origin.encodedPath().equals("/") || origin.query() != null)
            throw new IOException("Invalid server address");
        HttpUrl url = origin.newBuilder().encodedPath(path).encodedQuery(query).build();
        Request.Builder r = new Request.Builder().url(url)
                .header("x-amp-password", access.getString("password"))
                .header("x-amp-server", access.getString("server_id"))
                .header("x-amp-library", access.getString("library_id"));
        // The signature covers the path and query exactly as sent.
        String signed = url.encodedPath() + (url.encodedQuery() == null ? "" : "?" + url.encodedQuery());
        for (java.util.Map.Entry<String, String> h : DeviceKey.headers(method, signed).entrySet()) r.header(h.getKey(), h.getValue());
        if (body != null) r.method(method, RequestBody.create(MediaType.parse("application/json"), body.toString()));
        else r.get();
        OkHttpClient client = new OkHttpClient.Builder().proxy(Proxy.NO_PROXY).followRedirects(false).followSslRedirects(false)
                .connectTimeout(5, TimeUnit.SECONDS).readTimeout(20, TimeUnit.SECONDS).build();
        try (Response response = client.newCall(r.build()).execute()) {
            ByteArrayOutputStream bytes = new ByteArrayOutputStream();
            if (response.body() != null) try (InputStream in = response.body().byteStream()) {
                byte[] buffer = new byte[4096]; int n;
                while ((n = in.read(buffer)) != -1) { if (bytes.size() + n > 262144) throw new IOException("Reply too large"); bytes.write(buffer, 0, n); }
            }
            String text = bytes.toString("UTF-8");
            if (response.code() == 404 && path.startsWith("/api/library/versions")) throw new IOException("This song isn't in the server Library, so its versions are unknown");
            if (response.code() == 404) throw new IOException("This server needs an update to switch versions");
            if (!response.isSuccessful()) {
                String detail = "";
                try { detail = new JSONObject(text).optString("error"); } catch (Exception ignored) {}
                throw new IOException(detail.isEmpty() ? "Server said " + response.code() : detail);
            }
            return text.isEmpty() ? new JSONObject() : new JSONObject(text);
        }
    }
}
