package cloud.gitwide.ampverse;

import android.content.Context;
import androidx.media3.common.MediaItem;
import java.util.Iterator;
import org.json.*;

/** An explicit playlist edit, never deletion of a music file. */
final class PhonePlaylistDislike {
    static String serverKey(MediaItem item) {
        if(item==null)return "";
        int at=item.mediaId.lastIndexOf("song_");
        if(at>=0&&item.mediaId.length()>=at+69){String key=item.mediaId.substring(at,at+69);if(key.matches("song_[0-9a-f]{64}"))return key;}
        return "";
    }
    static JSONObject edit(JSONObject document,boolean smart,String song)throws JSONException {
        JSONObject next=PlaylistSyncModel.copy(document);
        if(smart){JSONArray excluded=next.optJSONArray("excluded");if(excluded==null)excluded=new JSONArray();if(!PhoneSmartRules.contains(excluded,song))excluded.put(song);next.put("excluded",excluded);}
        else {String field=next.has("tracks")?"tracks":"songs";JSONArray old=next.getJSONArray(field),kept=new JSONArray();for(int n=0;n<old.length();n++){Object value=old.get(n);String id=value instanceof JSONObject?((JSONObject)value).getString("track_key"):String.valueOf(value);if(!song.equals(id))kept.put(value);}next.put(field,kept);}
        return next;
    }
    static void save(Context context,JSONObject source,MediaItem item)throws Exception {
        JSONObject current=null;JSONArray lists=PhonePlaylists.read(context);
        for(int n=0;n<lists.length();n++){JSONObject row=lists.getJSONObject(n);if(source.optString("id").equals(row.optString("id"))&&source.optString("_sync_binding").equals(row.optString("_sync_binding"))){current=row;break;}}
        if(current==null)throw new IllegalStateException("Load this song from its Library playlist before using Dislike.");
        if(current.has("_sync_envelope")){
            String key=serverKey(item);JSONObject state=PlaylistSync.stateFor(context,current);
            PrivateLibraryPlayback.Binding binding=PrivateLibraryPlayback.binding(item);
            if(binding!=null&&(!binding.server.equals(state.getString("server_id"))||!binding.library.equals(state.getString("library_id"))))throw new IllegalStateException("This deck belongs to a different server playlist.");
            LibraryOffline.requireCurrent(context,java.util.Collections.singletonList(item));
            if(key.isEmpty()){JSONObject maps=state.getJSONObject("mappings");Iterator<String> ids=maps.keys();while(ids.hasNext()){String id=ids.next();if(item.mediaId.equals(maps.optString(id))){key=id;break;}}}
            JSONObject streamed=PrivateLibraryPlayback.reference(item);
            if(streamed!=null&&!streamed.getString("track_key").equals(key))throw new IllegalStateException("This song does not match its server reference.");
            boolean matched=streamed!=null||state.getJSONObject("catalog").has(key);
            if(!matched&&!key.isEmpty()&&LibraryOffline.saved(context,current)!=null)for(MediaItem known:LibraryOffline.items(context,current))if(known.mediaId.equals(item.mediaId)&&known.localConfiguration!=null&&item.localConfiguration!=null&&known.localConfiguration.uri.equals(item.localConfiguration.uri)){matched=true;break;}
            if(key.isEmpty()||!matched)throw new IllegalStateException("This song cannot be matched to the playlist's server.");
            JSONObject envelope=current.getJSONObject("_sync_envelope");
            PlaylistSync.saved(context,current,edit(envelope.getJSONObject("document"),"smart".equals(envelope.getString("kind")),key));
        }else PhonePlaylists.save(context,edit(current,current.optBoolean("smart"),item.mediaId));
    }
}
