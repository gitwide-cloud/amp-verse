package cloud.gitwide.ampverse;

import android.app.Activity;
import android.app.AlertDialog;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.os.Build;
import android.widget.EditText;
import android.widget.Toast;
import java.util.UUID;
import java.util.HashSet;
import java.util.Set;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import org.json.JSONArray;
import org.json.JSONObject;

final class PlaylistSharingUi {
    private static final String LINK_PREFIX = "ampverse://playlist/";
    static final String OPEN_REQUESTS = "open-playlist-requests";
    private static final String CHANNEL = "playlist-requests";

    @android.annotation.SuppressLint("NotificationPermission")
    static void notifyIncoming(Context context, String device, JSONArray previous, JSONArray current) {
        // The host declares this permission. Add-ons compile the shared code with their own manifests.
        if (Build.VERSION.SDK_INT >= 33 && context.checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS)
            != PackageManager.PERMISSION_GRANTED) return;
        NotificationManager manager = context.getSystemService(NotificationManager.class);
        if (manager == null || !manager.areNotificationsEnabled()) return;
        Set<String> known = new HashSet<>();
        if (previous != null) for (int i = 0; i < previous.length(); i++) {
            JSONObject row = previous.optJSONObject(i);
            if (row != null) known.add(row.optString("id"));
        }
        int count = 0;
        JSONObject latest = null;
        for (int i = 0; i < current.length(); i++) {
            JSONObject row = current.optJSONObject(i);
            if (row != null && device.equals(row.optString("to")) && row.isNull("accepted") && !known.contains(row.optString("id"))) {
                latest = row;
                count++;
            }
        }
        if (latest == null) return;
        manager.createNotificationChannel(new NotificationChannel(CHANNEL,"Playlist requests",NotificationManager.IMPORTANCE_DEFAULT));
        Intent show = new Intent(context, MainActivity.class).putExtra("module","AMP Library")
            .putExtra("library_tab","Playlists").putExtra(OPEN_REQUESTS,true)
            .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP | Intent.FLAG_ACTIVITY_SINGLE_TOP);
        PendingIntent open = PendingIntent.getActivity(context,0,show,PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        String title = count == 1 ? "Playlist request" : count + " new playlist requests";
        String text = count == 1 ? latest.optString("other_name") + " asked for “" + latest.optString("playlist_name") + "”" : "Open AMP Verse to review them";
        try {
            manager.notify(CHANNEL,1,new Notification.Builder(context,CHANNEL)
                .setSmallIcon(android.R.drawable.ic_dialog_info).setContentTitle(title).setContentText(text)
                .setVisibility(Notification.VISIBILITY_PRIVATE).setContentIntent(open).setAutoCancel(true).build());
        } catch (SecurityException ignored) { /* The request remains in the app if permission changed. */ }
    }

    private interface Result {
        void show(JSONObject reply) throws Exception;
    }

    private static void send(Activity activity, JSONObject playlist, String path, JSONObject payload, Result result) {
        ExecutorService worker = Executors.newSingleThreadExecutor();
        worker.execute(() -> {
            try {
                JSONObject reply = PlaylistSync.shareRequest(activity.getApplicationContext(), playlist, path, payload);
                activity.runOnUiThread(() -> {
                    if (activity.isFinishing() || activity.isDestroyed()) return;
                    try { result.show(reply); } catch (Exception error) { explain(activity, error); }
                });
            } catch (Exception error) {
                activity.runOnUiThread(() -> explain(activity, error));
            } finally {
                worker.shutdown();
            }
        });
    }

    private static void explain(Activity activity, Exception error) {
        Toast.makeText(activity, PlainError.message(error), Toast.LENGTH_LONG).show();
    }

    static void ask(Activity activity, JSONObject playlist, Runnable sent) {
        try {
            JSONObject body = new JSONObject().put("document_id", playlist.getJSONObject("_sync_envelope").getString("document_id"));
            send(activity, playlist, "/api/requests", body, reply -> {
                sent.run();
                Toast.makeText(activity, "Playlist request sent", Toast.LENGTH_SHORT).show();
            });
        } catch (Exception error) { explain(activity, error); }
    }

    static void requests(Activity activity) {
        send(activity, null, "/api/requests", null, reply -> {
            JSONArray requests = reply.getJSONArray("requests");
            String device = DeviceKey.id(activity);
            String[] labels = new String[requests.length()];
            for (int i = 0; i < labels.length; i++) {
                JSONObject row = requests.getJSONObject(i);
                boolean incoming = device.equals(row.getString("to"));
                String status = row.isNull("accepted") ? "Waiting" : row.getBoolean("accepted") ? "Shared" : "Declined";
                labels[i] = row.getString("playlist_name") + " · " + (incoming ? "From " : "To ")
                    + row.getString("other_name") + " · " + status;
            }
            AlertDialog.Builder dialog = new AlertDialog.Builder(activity).setTitle("Playlist requests").setNegativeButton("Close", null);
            if (labels.length == 0) dialog.setMessage("No playlist requests");
            else dialog.setItems(labels, (shown, position) -> {
                try {
                    JSONObject row = requests.getJSONObject(position);
                    if (device.equals(row.getString("to")) && row.isNull("accepted")) answer(activity, row);
                    else if (row.optBoolean("accepted")) PlaylistSync.wake(activity);
                } catch (Exception error) { explain(activity, error); }
            });
            dialog.show();
        });
    }

    private static void answer(Activity activity, JSONObject request) throws Exception {
        String message = request.getString("other_name") + " asked for “" + request.getString("playlist_name") + "”.";
        new AlertDialog.Builder(activity).setTitle("Share this playlist?").setMessage(message)
            .setPositiveButton("Share", (d,n) -> sendAnswer(activity, request, true))
            .setNeutralButton("Decline", (d,n) -> sendAnswer(activity, request, false))
            .setNegativeButton("Cancel", null).show();
    }

    private static void sendAnswer(Activity activity, JSONObject request, boolean share) {
        try {
            String path = "/api/requests/" + android.net.Uri.encode(request.getString("id")) + "/answer";
            send(activity, null, path, new JSONObject().put("share", share), reply -> requests(activity));
        } catch (Exception error) { explain(activity, error); }
    }

    static void copyLink(Activity activity, JSONObject playlist) {
        new AlertDialog.Builder(activity).setTitle("Copy a private playlist link?")
            .setMessage("Anyone paired to this server who has the link can open this playlist.")
            .setPositiveButton("Copy link", (d,n) -> {
                try {
                    JSONObject body = new JSONObject().put("document_id", playlist.getJSONObject("_sync_envelope").getString("document_id"));
                    send(activity, playlist, "/api/playlist-links", body, reply -> {
                        ClipboardManager clipboard = (ClipboardManager) activity.getSystemService(Context.CLIPBOARD_SERVICE);
                        clipboard.setPrimaryClip(ClipData.newPlainText("AMP Verse playlist", LINK_PREFIX + reply.getString("code")));
                        Toast.makeText(activity, "Playlist link copied", Toast.LENGTH_SHORT).show();
                    });
                } catch (Exception error) { explain(activity, error); }
            }).setNegativeButton("Cancel", null).show();
    }

    static void openLink(Activity activity) {
        openLink(activity, "");
    }

    static String incomingLink(Intent intent) {
        if (intent == null || !Intent.ACTION_VIEW.equals(intent.getAction())) return null;
        String incoming = intent.getDataString();
        if (incoming == null) return null;
        try {
            return LINK_PREFIX + linkCode(incoming);
        } catch (IllegalArgumentException error) {
            return null;
        }
    }

    static void openLink(Activity activity, String initialLink) {
        EditText input = new EditText(activity);
        input.setHint("Paste a playlist link");
        input.setSingleLine(true);
        input.setText(initialLink);
        AlertDialog dialog = new AlertDialog.Builder(activity).setTitle("Open playlist link").setView(input)
            .setPositiveButton("Open", null).setNegativeButton("Cancel", null).create();
        dialog.setOnShowListener(event -> dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener(button -> {
            String code;
            try { code = linkCode(input.getText().toString()); }
            catch (IllegalArgumentException error) { input.setError("Paste an AMP Verse playlist link"); return; }
            try {
                send(activity, null, "/api/playlist-links/open", new JSONObject().put("code", code), reply -> {
                    dialog.dismiss();
                    Toast.makeText(activity, "Playlist shared with this phone", Toast.LENGTH_SHORT).show();
                });
            } catch (Exception error) { explain(activity, error); }
        }));
        dialog.show();
    }

    static String linkCode(String pasted) {
        String text = pasted.trim();
        if (!text.startsWith(LINK_PREFIX)) throw new IllegalArgumentException();
        String code = text.substring(LINK_PREFIX.length());
        if (!UUID.fromString(code).toString().equals(code)) throw new IllegalArgumentException();
        return code;
    }
}
