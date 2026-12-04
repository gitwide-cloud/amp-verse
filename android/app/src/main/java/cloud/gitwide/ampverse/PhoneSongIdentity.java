package cloud.gitwide.ampverse;

import androidx.media3.common.MediaItem;
import java.util.*;
import org.json.JSONObject;

/** Repeat aliases never replace persistent library IDs or modify preparation. */
final class PhoneSongIdentity {
    private PhoneSongIdentity() {}
    static String normalize(String value) {
        StringBuilder out=new StringBuilder(),bracket=new StringBuilder();boolean inside=false;
        for(char c:value.toLowerCase(Locale.ROOT).toCharArray()) {
            if((c=='('||c=='[')&&!inside){inside=true;bracket.setLength(0);}
            else if((c==')'||c==']')&&inside){if(!bracket.toString().matches(".*(?:^|[^\\p{L}\\p{N}])(mix|remix|edit)(?:[^\\p{L}\\p{N}]|$).*"))out.append(bracket);out.append(' ');inside=false;}
            else if(inside)bracket.append(c);else out.append(c);
        }
        if(inside)out.append(bracket);
        String text=out.toString().replaceAll("[^\\p{L}\\p{N}]+"," ").trim();
        return text.replaceFirst("(?:^| )(?:feat|ft|featuring)(?: |$).*","").trim();
    }
    private static String tag(JSONObject p,String key,String embedded,String display) {
        Object value=p.opt(key);if(!(value instanceof String)){JSONObject tags=p.optJSONObject("embedded_tags");value=tags==null?null:tags.opt(embedded);}
        return value instanceof String?(String)value:display;
    }
    private static boolean hash(JSONObject a,JSONObject b,String key) {
        String left=a.optString(key,"");return left.matches("[a-fA-F0-9]{64}")&&left.equalsIgnoreCase(b.optString(key,""));
    }
    static boolean same(JSONObject a,String aTitle,String aArtist,JSONObject b,String bTitle,String bArtist) {
        a=PhoneSmartRules.extensions(a);b=PhoneSmartRules.extensions(b);
        if(hash(a,b,"audio_sha256")||hash(a,b,"source_sha256"))return true;
        String artist=normalize(tag(a,"artist","TrackArtist",aArtist)),title=normalize(tag(a,"title","TrackTitle",aTitle));
        return !artist.isEmpty()&&!artist.equals("unknown")&&!artist.equals("unknown artist")&&!title.isEmpty()
            &&artist.equals(normalize(tag(b,"artist","TrackArtist",bArtist)))&&title.equals(normalize(tag(b,"title","TrackTitle",bTitle)));
    }
    static boolean same(MediaItem a,MediaItem b) {
        if(a==null||b==null)return false;
        return !Collections.disjoint(keys(a),keys(b));
    }
    static Set<String> keys(MediaItem item) {
        Set<String> result=new HashSet<>();if(item==null)return result;
        if(!item.mediaId.isEmpty())result.add("id:"+item.mediaId);
        if(item.localConfiguration!=null)result.add("uri:"+item.localConfiguration.uri);
        JSONObject p=PhoneSmartRules.extensions(DjEngine.preparation(item));
        for(String key:new String[]{"audio_sha256","source_sha256"}){String hash=p.optString(key,"");if(hash.matches("[a-fA-F0-9]{64}"))result.add(key+":"+hash.toLowerCase(Locale.ROOT));}
        String artist=normalize(tag(p,"artist","TrackArtist",item.mediaMetadata.artist==null?"":item.mediaMetadata.artist.toString()));
        String title=normalize(tag(p,"title","TrackTitle",item.mediaMetadata.title==null?"":item.mediaMetadata.title.toString()));
        if(!artist.isEmpty()&&!artist.equals("unknown")&&!artist.equals("unknown artist")&&!title.isEmpty())result.add("name:"+artist+"\0"+title);
        return result;
    }
}
