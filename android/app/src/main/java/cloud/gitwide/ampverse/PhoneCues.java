package cloud.gitwide.ampverse;
import android.content.*;
import androidx.media3.common.MediaItem;
import org.json.*;
import java.util.*;
final class PhoneCues {
 static String identity(MediaItem item){
  if(PrivateLibraryPlayback.owns(item)&&item.mediaMetadata.extras!=null){String stable=item.mediaMetadata.extras.getString("amp-private-cue-identity");if(stable!=null&&!stable.isEmpty())return stable;}
  PrivateLibraryPlayback.Binding binding=PrivateLibraryPlayback.binding(item);
  if(binding!=null&&item.localConfiguration!=null)return "server:"+binding.server+":"+binding.library+":"+item.localConfiguration.uri.getQueryParameter("path");
  return item.mediaId;
 }
 static long saved(JSONObject prep,int slot){return PhoneCueMigration.saved(prep,slot);}
 static long seconds(Context c,MediaItem item,int slot){SharedPreferences p=c.getSharedPreferences("phone-cues",0);String key=identity(item)+":"+slot;return p.contains(key)?p.getLong(key,0):saved(DjEngine.preparation(item),slot);}
 static void save(Context c,MediaItem item,int slot,long value){c.getSharedPreferences("phone-cues",0).edit().putLong(identity(item)+":"+slot,value).putBoolean(identity(item)+":manual:"+slot,true).apply();}
 static Runnable migration(Context c,String id,JSONObject previous,JSONObject incoming,JSONArray conflicts)throws JSONException{
  SharedPreferences p=c.getSharedPreferences("phone-cues",0);
  return PhoneCueMigration.plan(new PhoneCueMigration.Store(){
   private SharedPreferences.Editor edit;
   public Long value(String key){return p.contains(key)?p.getLong(key,0):null;}
   public boolean manual(String key){return p.getBoolean(key,false);}
   private SharedPreferences.Editor editor(){if(edit==null)edit=p.edit();return edit;}
   public void remove(String key){editor().remove(key);}
   public void markManual(String key){editor().putBoolean(key,true);}
   public void flush(){if(edit!=null)edit.apply();}
  },id,previous,incoming,conflicts);
 }
}
