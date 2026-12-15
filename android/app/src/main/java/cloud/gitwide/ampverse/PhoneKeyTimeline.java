package cloud.gitwide.ampverse;

import java.nio.charset.StandardCharsets;
import org.json.JSONArray;
import org.json.JSONObject;

/** Reads source-time key evidence only. No audio analysis, playback or metadata writes. */
final class PhoneKeyTimeline {
    static int keyCode(String key){if(key==null)return 0;key=key.trim().toUpperCase(java.util.Locale.ROOT);if(!key.matches("(1[0-2]|[1-9])[AB]"))return 0;return Integer.parseInt(key.substring(0,key.length()-1))+(key.endsWith("B")?12:0);}
    static final class Key {
        final int code;
        final double confidence;
        Key(int code,double confidence){this.code=code;this.confidence=confidence;}
    }
    private static Object field(JSONObject p,String key){return PhoneMixSections.field(p,key);}
    private static IllegalArgumentException invalid(){return new IllegalArgumentException("The song's key timeline does not match its saved analysis.");}
    private static double number(JSONObject p,String key){Object v=p.opt(key);if(!(v instanceof Number))throw invalid();double n=((Number)v).doubleValue();if(!Double.isFinite(n))throw invalid();return n;}
    private static boolean bool(JSONObject p,String key){Object v=p.opt(key);if(v==null)return false;if(!(v instanceof Boolean))throw invalid();return (Boolean)v;}
    private static JSONObject object(Object value){if(value==null||value==JSONObject.NULL)return null;if(!(value instanceof JSONObject))throw invalid();return (JSONObject)value;}
    private static String text(Object value){if(!(value instanceof String))throw invalid();return (String)value;}
    private static Key scalar(JSONObject p,JSONObject analysis){
        int code=keyCode(p.optString("harmonic_key",""));
        boolean manual="manual".equals(field(p,"key_source"))||bool(p,"manual_override")||(analysis!=null&&bool(analysis,"reviewed"));
        double confidence=manual?1:analysis==null?0:analysis.optDouble("key_confidence",0);
        if(!Double.isFinite(confidence)||confidence<0||confidence>1)throw invalid();
        return new Key(code,confidence);
    }
    private static Key validateSegment(JSONObject s,double previous,double duration){
        if(s==null)throw invalid();double start=number(s,"start"),end=number(s,"end"),confidence=number(s,"confidence");
        if(start<0||Math.abs(start-previous)>1e-6||end<=start||end>duration||confidence<0||confidence>1)throw invalid();
        Object key=s.opt("key"),code=s.opt("harmonic_key");
        if((key==null||key==JSONObject.NULL)&&(code==null||code==JSONObject.NULL)&&confidence==0)return new Key(0,0);
        String name=text(key),label=text(code);int parsed=keyCode(label);
        if(name.isEmpty()||name.getBytes(StandardCharsets.UTF_8).length>16||name.chars().anyMatch(Character::isISOControl)||confidence<.06||parsed==0)throw invalid();
        String canonical=(parsed>12?parsed-12:parsed)+(parsed>12?"B":"A");if(!canonical.equals(label))throw invalid();
        return new Key(parsed,confidence);
    }
    private static void validateSeries(JSONArray series,double duration){
        if(series==null||series.length()==0)return;double previous=0;
        for(int i=0;i<series.length();i++){JSONObject s=series.optJSONObject(i);validateSegment(s,previous,duration);previous=number(s,"end");}
        if(Math.abs(previous-duration)>1e-6)throw invalid();
    }
    static final class Cursor {
        private final Key scalar;
        private final double duration;
        private final double[] starts;
        private final Key[] keys;
        Cursor(Key scalar){this.scalar=scalar;duration=0;starts=new double[0];keys=new Key[0];}
        Cursor(JSONArray segments,double duration){this.scalar=null;this.duration=duration;starts=new double[segments.length()];keys=new Key[segments.length()];
            for(int i=0;i<starts.length;i++){JSONObject segment=segments.optJSONObject(i);starts[i]=number(segment,"start");keys[i]=validateSegment(segment,starts[i],duration);}}
        Key at(double seconds){if(scalar!=null)return scalar;if(!Double.isFinite(seconds)||seconds<0||seconds>duration)throw invalid();
            int low=0,high=starts.length;while(low<high){int mid=(low+high)>>>1;if(starts[mid]<=seconds)low=mid+1;else high=mid;}return keys[Math.max(0,low-1)];}
    }
    static Key at(JSONObject p,double seconds){return read(p).at(seconds);}
    /** Outgoing cuts are exclusive; current and incoming positions remain right-hand. */
    static Key before(JSONObject p,double seconds){return at(p,seconds>0?Math.nextDown(seconds):seconds);}
    /** Immutable validated primitives, parsed once by a deck/UI owner. */
    static Cursor read(JSONObject p){

        JSONObject analysis=object(field(p,"analysis"));
        if("manual".equals(field(p,"key_source")))return new Cursor(scalar(p,analysis));
        Object raw=field(p,"key_timeline");
        if(raw==null)return new Cursor(scalar(p,analysis));
        JSONObject timeline=object(raw);if(timeline==null)throw invalid();
        Object version=timeline.opt("version");if(!(version instanceof Integer||version instanceof Long)||((Number)version).longValue()!=1||!"amp-chroma-viterbi-1".equals(timeline.opt("method")))throw invalid();
        String source=text(timeline.opt("source_sha256"));if(!source.matches("[0-9a-fA-F]{64}")||!source.equals(field(p,"source_sha256")))throw invalid();
        double duration=number(timeline,"duration");boolean reviewed=bool(timeline,"reviewed");
        if(duration<=0||duration>21600||(analysis==null&&!reviewed)||(analysis!=null&&Math.abs(number(analysis,"duration")-duration)>1e-6))throw invalid();
        JSONArray segments=timeline.optJSONArray("segments"),sections=timeline.optJSONArray("section_keys");
        if(segments==null||segments.length()==0||segments.length()>8192||(timeline.has("section_keys")&&sections==null)||segments.length()+(sections==null?0:sections.length())>8192)throw invalid();
        validateSeries(segments,duration);validateSeries(sections,duration);
        if(!reviewed&&(bool(p,"manual_override")||(analysis!=null&&bool(analysis,"reviewed"))))return new Cursor(scalar(p,analysis));
        return new Cursor(segments,duration);
    }
}
