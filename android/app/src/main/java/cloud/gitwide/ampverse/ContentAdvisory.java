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
