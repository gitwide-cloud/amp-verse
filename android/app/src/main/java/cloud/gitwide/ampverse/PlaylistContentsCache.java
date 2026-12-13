package cloud.gitwide.ampverse;

import android.content.Context;
import android.util.AtomicFile;
import java.io.*;
import java.nio.charset.StandardCharsets;
import org.json.JSONObject;

/** App-private song labels, never passwords or audio. Explicitly marked saved when shown offline. */
final class PlaylistContentsCache {
    private static final Object LOCK = new Object();
    private PlaylistContentsCache() {}
    private static AtomicFile file(Context context, JSONObject list) throws Exception {
        return new AtomicFile(new File(context.getFilesDir(), "playlist-contents/" + LibraryOffline.key(list) + ".json"));
    }
    static JSONObject read(Context context, JSONObject list, JSONObject state) throws Exception {
        synchronized (LOCK) {
            try (InputStream input = file(context, list).openRead(); ByteArrayOutputStream bytes = new ByteArrayOutputStream()) {
                byte[] block = new byte[8192];
                int count;
                while ((count = input.read(block)) != -1) {
                    if (bytes.size() + count > PlaylistContentsData.MAX_BYTES) throw new IOException("Saved song list exceeds the phone limit");
                    bytes.write(block, 0, count);
                }
                return PlaylistContentsData.validate(new JSONObject(bytes.toString(StandardCharsets.UTF_8.name())),
                    state.getString("server_id"), state.getString("library_id"), list.getJSONObject("_sync_envelope"));
            } catch (FileNotFoundException absent) { return null; }
        }
    }
    static void write(Context context, JSONObject list, JSONObject state, JSONObject data) throws Exception {
        byte[] bytes = PlaylistContentsData.validate(data, state.getString("server_id"), state.getString("library_id"),
            list.getJSONObject("_sync_envelope")).toString().getBytes(StandardCharsets.UTF_8);
        synchronized (LOCK) {
            AtomicFile file = file(context, list);
            File parent = file.getBaseFile().getParentFile();
            if (!parent.isDirectory() && !parent.mkdirs()) throw new IOException("Song list could not be saved for offline browsing");
            FileOutputStream output = file.startWrite();
            try { output.write(bytes); output.getFD().sync(); file.finishWrite(output); }
            catch (Exception error) { file.failWrite(output); throw error; }
        }
    }
}
