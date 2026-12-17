package cloud.gitwide.ampverse;

import android.content.Context;
import android.os.Bundle;
import androidx.media3.common.*;
import java.util.*;
import org.json.*;

/** Small playlist identity on queued songs; membership changes never restart the audible Player item. */
final class PlaylistPlaybackSource {
    private static final String EXTRA="amp-playlist-source";
    private PlaylistPlaybackSource() {}
    static List<MediaItem> bind(Context context,List<MediaItem> items,JSONObject list)throws Exception {
        if(!list.has("id"))return items;
        JSONObject source=new JSONObject().put("id",list.getString("id"));
        if(list.has("_sync_envelope"))source.put("_sync_binding",list.getString("_sync_binding")).put("_sync_envelope",
            new JSONObject().put("document_id",list.getJSONObject("_sync_envelope").getString("document_id")));
        String identity=source.toString();if(identity.length()>4096)throw new JSONException("Playlist identity exceeds the phone limit");
        Resolved resolved=membership(context,source);PlaylistMembership policy=resolved.policy;
        if(!resolved.smart){JSONObject original=list.has("_sync_envelope")?list.getJSONObject("_sync_envelope").getJSONObject("document"):list;String field=list.has("_sync_envelope")?"tracks":"songs";
            if(!original.getJSONArray(field).toString().equals(resolved.document.getJSONArray(field).toString()))throw new java.io.IOException("Playlist order changed while preparing. Reopen it and press Play again; current playback was kept");}
        List<MediaItem> bound=new ArrayList<>(items.size());
        for(MediaItem item:items){if(!policy.allows(item.mediaId,PhonePlaylistDislike.serverKey(item)))continue;Bundle extras=item.mediaMetadata.extras==null?new Bundle():new Bundle(item.mediaMetadata.extras);extras.putString(EXTRA,identity);
            bound.add(item.buildUpon().setMediaMetadata(item.mediaMetadata.buildUpon().setExtras(extras).build()).build());}
        if(bound.isEmpty())throw new java.io.IOException("No available songs are included in this playlist; current playback was kept");
        return bound;
    }
    /** Only a playlist started through Play in Player has this identity. */
    static JSONObject editableSource(Context context, MediaItem item) throws Exception {
        if (item == null || item.mediaMetadata.extras == null) return null;
        String identity = item.mediaMetadata.extras.getString(EXTRA, "");
        if (identity.isEmpty() || identity.length() > 4096) return null;
        JSONObject source = new JSONObject(identity);
        if (source.optString("id").isEmpty()) return null;
        if (source.has("_sync_envelope")) {
            JSONObject current = PlaylistSync.current(context, source);
            JSONObject envelope = current.getJSONObject("_sync_envelope");
            if (!DeviceKey.id(context).equals(envelope.optString("owner_device"))
                    || !source.getJSONObject("_sync_envelope").getString("document_id")
                            .equals(envelope.getString("document_id"))) return null;
        }
        Resolved resolved = membership(context, source);
        if (!resolved.policy.allows(item.mediaId, PhonePlaylistDislike.serverKey(item))) return null;
        return source.put("name", resolved.document.optString("name", "this playlist"));
    }

    static boolean dislikeCurrent(Context context, Player queue, MediaItem song, JSONObject source) throws Exception {
        if (queue == null || song == null || source == null || !song.equals(queue.getCurrentMediaItem())
                || !PlaylistSyncModel.equal(source, editableSource(context, queue.getCurrentMediaItem())))
            return false;
        PhonePlaylistDislike.save(context, source, song);
        // Remove other occurrences before advancing, including when Repeat is on.
        changed(context, queue);
        if (song.equals(queue.getCurrentMediaItem())) queue.removeMediaItem(queue.getCurrentMediaItemIndex());
        return true;
    }

    static JSONObject offlineList(Context context,java.io.File folder)throws Exception {
        JSONObject album=RadioOffline.album(folder),source=album.optJSONObject("source"),playlist=album.optJSONObject("playlist");
        if(!folder.getName().startsWith("library-"))return null;
        if(source==null||playlist==null)throw new java.io.IOException("Downloaded playlist identity is unavailable; audio was kept");
        String key=PlaylistSync.hash(source.getString("server_id")+"\n"+source.getString("library_id")),id=playlist.getString("id");
        JSONObject stub=new JSONObject().put("id","server-"+key.substring(0,12)+"-"+id).put("_sync_binding",key).put("_sync_envelope",new JSONObject().put("document_id",id));
        return PlaylistSync.current(context,stub);
    }
    private static final class Resolved {
        final PlaylistMembership policy;final JSONObject document;final boolean smart;
        Resolved(PlaylistMembership policy,JSONObject document,boolean smart){this.policy=policy;this.document=document;this.smart=smart;}
        static Resolved missing(){return new Resolved(PlaylistMembership.unavailable(),new JSONObject(),true);}
    }
    private static Resolved membership(Context context,JSONObject source)throws Exception {
        JSONObject current=null,mappings=new JSONObject();boolean server=source.has("_sync_envelope");
        if(server){try{current=PlaylistSync.current(context,source);}catch(PlaylistSync.PlaylistMissingException missing){return Resolved.missing();}mappings=PlaylistSync.stateFor(context,current).getJSONObject("mappings");}
        else{JSONArray lists=PhonePlaylists.local(context);for(int index=0;index<lists.length();index++){JSONObject row=lists.getJSONObject(index);if(source.getString("id").equals(row.optString("id"))){current=row;break;}}}
        if(current==null)return Resolved.missing();JSONObject envelope=current.optJSONObject("_sync_envelope"),document=envelope==null?current:envelope.getJSONObject("document");boolean smart=envelope==null?current.optBoolean("smart"):"smart".equals(envelope.getString("kind"));
        return new Resolved(PlaylistMembership.capture(document,smart,server,mappings),document,smart);
    }
    static void changed(Context context,Player player){
        Map<String,PlaylistMembership> policies=new HashMap<>();Set<String> unreadable=new HashSet<>();
        int current=player.getCurrentMediaItemIndex();
        for(int index=player.getMediaItemCount()-1;index>=0;index--){
            if(index==current)continue;MediaItem item=player.getMediaItemAt(index);Bundle extras=item.mediaMetadata.extras;String identity=extras==null?"":extras.getString(EXTRA,"");if(identity.isEmpty()||unreadable.contains(identity))continue;
            PlaylistMembership policy=policies.get(identity);
            if(policy==null){try{if(identity.length()>4096)throw new JSONException("Invalid playlist identity");policy=membership(context,new JSONObject(identity)).policy;}
                catch(Exception error){unreadable.add(identity);android.util.Log.w("AMPPlaylist","Playlist changes unavailable; existing queue was kept",error);continue;}policies.put(identity,policy);}
            if(!policy.allows(item.mediaId,PhonePlaylistDislike.serverKey(item)))player.removeMediaItem(index);
        }
    }
}
