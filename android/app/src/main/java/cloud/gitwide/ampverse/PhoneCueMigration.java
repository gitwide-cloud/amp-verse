package cloud.gitwide.ampverse;
import java.util.*;
import org.json.*;
/** Cue refresh decisions capture the baseline, then recheck edits at publication. */
final class PhoneCueMigration {
 interface Store {Long value(String key);boolean manual(String key);void remove(String key);void markManual(String key);void flush();}
 static long saved(JSONObject prep,int slot){for(String key:new String[]{"manual_cues","cues"}){JSONArray a=prep.optJSONArray(key);if(a!=null)for(int i=0;i<a.length();i++){JSONObject cue=a.optJSONObject(i);if(cue!=null&&cue.optInt("number",0)==slot+1){double value=cue.optDouble("seconds",Double.NaN);if(Double.isFinite(value)&&value>=0)return (long)(value*1000);}}}return -1;}
 static Runnable plan(Store store,String id,JSONObject previous,JSONObject incoming,JSONArray conflicts)throws JSONException{
  Map<Integer,Long> inherited=new LinkedHashMap<>();Set<Integer> manual=new HashSet<>();
  for(int slot=0;slot<8;slot++){String key=id+":"+slot;Long value=store.value(key);if(value==null)continue;long old=saved(previous,slot),next=saved(incoming,slot);if(store.manual(id+":manual:"+slot)||old!=value){manual.add(slot);if(next!=old&&next!=value)conflicts.put(new JSONObject().put("field","hot_cue").put("media_id",id).put("slot",slot).put("phone",value).put("desktop",next));}else inherited.put(slot,value);}
  return ()->{for(Map.Entry<Integer,Long> entry:inherited.entrySet()){String key=id+":"+entry.getKey();Long current=store.value(key);if(current!=null&&current.equals(entry.getValue())&&!store.manual(id+":manual:"+entry.getKey()))store.remove(key);}for(int slot:manual)if(store.value(id+":"+slot)!=null)store.markManual(id+":manual:"+slot);store.flush();};
 }
}
