package cloud.gitwide.ampverse;

import java.util.*;
import org.json.*;

/** A confirmed playlist edit retires its downloaded copies, never a phone original. */
final class OfflinePlaylistPrune {
    static JSONObject plan(JSONObject album,JSONObject envelope)throws Exception{
        JSONObject document=envelope.getJSONObject("document"),next=PlaylistSyncModel.copy(album);
        boolean smart="smart".equals(envelope.getString("kind"));Set<String> selected=new HashSet<>();
        JSONArray refs=document.optJSONArray(smart?"excluded":"tracks");
        if(refs==null&&!smart)throw new JSONException("Missing saved playlist tracks");
        if(refs!=null)for(int n=0;n<refs.length();n++)selected.add(smart?refs.getString(n):refs.getJSONObject(n).getString("track_key"));
        JSONArray kept=new JSONArray();Map<String,JSONObject> pending=new LinkedHashMap<>();
        JSONArray old=album.optJSONArray("pending_removals");if(old!=null)for(int n=0;n<old.length();n++){JSONObject item=old.getJSONObject(n);pending.put(item.getString("file"),item);}
        JSONArray items=album.getJSONArray("items");
        for(int n=0;n<items.length();n++){
            JSONObject item=items.getJSONObject(n);String key=item.getString("track_key");boolean remove=smart?selected.contains(key):!selected.contains(key);
            if(remove)pending.put(item.getString("file"),item);else kept.put(item);
        }
        // A file still referenced by a retained entry cannot be removed.
        for(int n=0;n<kept.length();n++)pending.remove(kept.getJSONObject(n).getString("file"));
        JSONArray removed=new JSONArray();for(JSONObject item:pending.values())removed.put(item);
        JSONObject playlist=next.getJSONObject("playlist");JSONArray paths=playlist.optJSONArray("tracks"),retainedPaths=new JSONArray();
        if(paths!=null){for(int n=0;n<paths.length();n++){String path=paths.getString(n);boolean remove=smart?selected.contains(PlaylistSyncModel.trackKey(path)):!selected.contains(PlaylistSyncModel.trackKey(path));if(!remove)retainedPaths.put(path);}playlist.put("tracks",retainedPaths);}
        next.put("items",kept).put("pending_removals",removed);return next;
    }
}
