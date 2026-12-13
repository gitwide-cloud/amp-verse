package cloud.gitwide.ampverse;

import java.util.*;
import org.json.*;

/** Cached playlist membership for future DJ choices; no disk access in selection or audio callbacks. */
final class PlaylistMembership {
    private final boolean exclude;
    private final Set<String> identities;
    private PlaylistMembership(boolean exclude,Set<String> identities){this.exclude=exclude;this.identities=identities;}
    static PlaylistMembership capture(JSONObject document,boolean smart,boolean server,JSONObject mappings)throws JSONException {
        Set<String> identities=new HashSet<>();
        JSONArray values=smart?document.optJSONArray("excluded"):document.getJSONArray(server?"tracks":"songs");
        if(values!=null)for(int index=0;index<values.length();index++){
            String id=server&&!smart?values.getJSONObject(index).getString("track_key"):values.getString(index);
            identities.add(id);String mapped=mappings.optString(id);if(!mapped.isEmpty())identities.add(mapped);
        }
        return new PlaylistMembership(smart,identities);
    }
    static PlaylistMembership unavailable(){return new PlaylistMembership(false,Collections.emptySet());}
    boolean allows(String mediaId,String serverKey){boolean present=identities.contains(mediaId)||!serverKey.isEmpty()&&identities.contains(serverKey);return exclude?!present:present;}
}
