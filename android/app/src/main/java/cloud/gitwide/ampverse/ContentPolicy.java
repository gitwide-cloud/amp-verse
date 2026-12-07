package cloud.gitwide.ampverse;
import org.json.*;

/** One policy view over portable filters; no duplicate persisted setting. */
final class ContentPolicy {
  static final int CUSTOM=-1,ANY=0,AVOID_EXPLICIT=1,CLEAN_ONLY=2;
  static final String[] LABELS={"Any","Avoid explicit (allow unknown)","Clean only (known clean)"};
  private static final class Preset {
    final String name;final int policy;
    Preset(String name,int policy){this.name=name;this.policy=policy;}
  }
  private static final Preset[] PRESET_VALUES={
    new Preset("Meeting",AVOID_EXPLICIT),new Preset("Walk-In",AVOID_EXPLICIT),
    new Preset("Recognition",AVOID_EXPLICIT),new Preset("Background",AVOID_EXPLICIT),
    new Preset("Everyday",AVOID_EXPLICIT),new Preset("Party",ANY)
  };
  static final String[] PRESETS=java.util.Arrays.stream(PRESET_VALUES).map(p->p.name).toArray(String[]::new);
  static void applyPreset(JSONObject document,int index)throws JSONException{
    if(index<0||index>=PRESET_VALUES.length)throw new IllegalArgumentException("Unknown content preset");
    apply(document,PRESET_VALUES[index].policy);
  }
  static int selected(JSONObject document){
    JSONArray filters=document.optJSONArray("filters");boolean any=false,clean=false;
    if(filters!=null)for(int i=0;i<filters.length();i++){
      JSONObject filter=filters.optJSONObject(i);if(filter==null)continue;String field=filter.optString("field");
      if(!field.equals("Clean")&&!field.equals("AvoidExplicit"))continue;
      any=true;if(!filter.optString("type").equals("Flag")||!Boolean.TRUE.equals(filter.opt("value")))return CUSTOM;
      clean|=field.equals("Clean");
    }return !any?ANY:clean?CLEAN_ONLY:AVOID_EXPLICIT;
  }
  static String label(int policy){return policy==CUSTOM?"Custom content rules":LABELS[policy];}
  static void apply(JSONObject document,int policy)throws JSONException{
    if(policy<0||policy>=LABELS.length)throw new IllegalArgumentException("Unknown content policy");
    JSONArray old=document.optJSONArray("filters"),filters=new JSONArray();
    if(old!=null)for(int i=0;i<old.length();i++){
      JSONObject filter=old.optJSONObject(i);String field=filter==null?"":filter.optString("field");
      if(!field.equals("Clean")&&!field.equals("AvoidExplicit"))filters.put(old.get(i));
    }
    if(policy!=ANY)filters.put(new JSONObject().put("type","Flag").put("field",policy==AVOID_EXPLICIT?"AvoidExplicit":"Clean").put("value",true));
    document.put("filters",filters);
  }
}
