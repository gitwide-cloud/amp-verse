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
            if(!after.has(key)||!sameJson(before.get(key),after.get(key),0))return false;
        }return true;
    }
    static boolean sameJson(Object first,Object second)throws org.json.JSONException {
        return sameJson(first,second,0);
    }
    private static boolean sameJson(Object first,Object second,int depth)throws org.json.JSONException {
        if(depth>64)return false;
        if(first instanceof JSONObject&&second instanceof JSONObject){
            JSONObject a=(JSONObject)first,b=(JSONObject)second;if(a.length()!=b.length())return false;
            java.util.Iterator<String> keys=a.keys();while(keys.hasNext()){String key=keys.next();if(!b.has(key)||!sameJson(a.get(key),b.get(key),depth+1))return false;}return true;
        }
        if(first instanceof JSONArray&&second instanceof JSONArray){
            JSONArray a=(JSONArray)first,b=(JSONArray)second;if(a.length()!=b.length())return false;
            for(int i=0;i<a.length();i++)if(!sameJson(a.get(i),b.get(i),depth+1))return false;return true;
        }
        if(first instanceof Number&&second instanceof Number){
            try{return new java.math.BigDecimal(first.toString()).compareTo(new java.math.BigDecimal(second.toString()))==0;}
            catch(NumberFormatException invalid){return false;}
        }
        return java.util.Objects.equals(first,second);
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
