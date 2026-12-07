package cloud.gitwide.ampverse;

import org.json.JSONArray;
import org.json.JSONObject;

/** Same conservative Clean decision as amp-core; titles never establish it. */
final class ContentAdvisory {
    private ContentAdvisory() {}

    static boolean isKnownClean(JSONObject preparation) {
        return "Clean".equals(classification(preparation));
    }
    static boolean isKnownExplicit(JSONObject preparation) {
        return "Explicit".equals(classification(preparation));
    }
    static boolean valid(Object value) {
        return "Clean".equals(value)||"Explicit".equals(value)||"Unknown".equals(value);
    }
    /** Both supported locations belong to the captured review, including masked legacy values. */
    static boolean sameManual(JSONObject before,JSONObject after)throws org.json.JSONException {
        if(before.has("content_advisory")!=after.has("content_advisory")||!SyncMerge.same(before.opt("content_advisory"),after.opt("content_advisory")))return false;
        JSONObject a=before.optJSONObject("extensions"),b=after.optJSONObject("extensions");
        boolean oldPresent=a!=null&&a.has("content_advisory"),newPresent=b!=null&&b.has("content_advisory");
        return oldPresent==newPresent&&SyncMerge.same(a==null?null:a.opt("content_advisory"),b==null?null:b.opt("content_advisory"));
    }
    static JSONObject withManual(JSONObject preparation,String value)throws org.json.JSONException {
        if(!valid(value))throw new IllegalArgumentException("Unknown content marking");
        return new JSONObject(preparation.toString()).put("content_advisory",value);
    }
    /** Only the canonical root marking may change; every other value stays intact. */
    static boolean onlyManualChanged(JSONObject before,JSONObject after)throws org.json.JSONException {
        if(!valid(after.opt("content_advisory")))return false;
        int oldSize=before.length()-(before.has("content_advisory")?1:0),newSize=after.length()-1;
        if(oldSize!=newSize)return false;
        java.util.Iterator<String> keys=before.keys();
        while(keys.hasNext()){String key=keys.next();if(key.equals("content_advisory"))continue;
            if(!after.has(key)||!SyncMerge.same(before.get(key),after.get(key)))return false;
        }return true;
    }
    private static String classification(JSONObject preparation) {
        JSONObject values = PhoneSmartRules.extensions(preparation);
        // An explicit Unknown (or malformed override) must not fall back to tags.
        if (values.has("content_advisory")) {
            Object manual=values.opt("content_advisory");
            return "Clean".equals(manual)?"Clean":"Explicit".equals(manual)?"Explicit":"Unknown";
        }
        JSONArray tags = PhoneSmartRules.object(values, "embedded_tags")
                .optJSONArray("ParentalAdvisory");
        if (tags == null || tags.length() == 0) return "Unknown";
        String found=null;
        for (int i = 0; i < tags.length(); i++) {
            Object tag = tags.opt(i);
            if (!(tag instanceof String)) return "Unknown";
            String value = ((String) tag).trim();
            String current=value.equals("2")||value.equals("Clean")||value.equals("clean")?"Clean"
                :value.equals("1")||value.equals("4")||value.equals("Explicit")||value.equals("explicit")?"Explicit":"Unknown";
            if(current.equals("Unknown")||found!=null&&!found.equals(current))return "Unknown";
            found=current;
        }
        return found==null?"Unknown":found;
    }
}
