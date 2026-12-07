package cloud.gitwide.ampverse;

import android.os.Bundle;
import androidx.media3.common.MediaItem;
import java.util.Objects;
import org.json.*;

/** Content-only adoption must leave source configuration and frozen gain alone. */
final class AdvisoryMediaItem {
  private static final String PREPARATION="amp-preparation";
  private AdvisoryMediaItem(){}
  static MediaItem withManual(MediaItem item,String value)throws JSONException{
    Bundle extras=item.mediaMetadata.extras==null?new Bundle():new Bundle(item.mediaMetadata.extras);
    String packed=extras.getString(PREPARATION,"{}");if(packed==null)throw new IllegalArgumentException("Preparation metadata is missing");
    extras.putString(PREPARATION,ContentAdvisory.withManual(new JSONObject(packed),value).toString());
    return item.buildUpon().setMediaMetadata(item.mediaMetadata.buildUpon().setExtras(extras).build()).build();
  }
  static String manual(MediaItem item)throws JSONException{
    if(item.mediaMetadata.extras==null)throw new IllegalArgumentException("Content marking is missing");
    Object value=new JSONObject(item.mediaMetadata.extras.getString(PREPARATION,"{}")).opt("content_advisory");
    if(!ContentAdvisory.valid(value))throw new IllegalArgumentException("Unknown content marking");return (String)value;
  }
  static boolean onlyManualChanged(MediaItem before,MediaItem after){
    if(!before.buildUpon().setMediaMetadata(after.mediaMetadata).build().equals(after))return false;
    if(!before.mediaMetadata.buildUpon().setExtras(null).build().equals(after.mediaMetadata.buildUpon().setExtras(null).build()))return false;
    Bundle a=before.mediaMetadata.extras==null?new Bundle():new Bundle(before.mediaMetadata.extras);
    Bundle b=after.mediaMetadata.extras==null?new Bundle():new Bundle(after.mediaMetadata.extras);
    String oldPrep=a.getString(PREPARATION,"{}"),newPrep=b.getString(PREPARATION,"{}");a.remove(PREPARATION);b.remove(PREPARATION);
    if(oldPrep==null||newPrep==null||!sameBundle(a,b,0))return false;
    try{return ContentAdvisory.onlyManualChanged(new JSONObject(oldPrep),new JSONObject(newPrep));}
    catch(JSONException invalid){return false;}
  }
  private static boolean sameBundle(Bundle a,Bundle b,int depth){
    if(depth>32||!a.keySet().equals(b.keySet()))return false;
    for(String key:a.keySet()){
      Object x=a.get(key),y=b.get(key);
      if(x instanceof Bundle&&y instanceof Bundle){if(!sameBundle((Bundle)x,(Bundle)y,depth+1))return false;}
      else if(!Objects.deepEquals(x,y))return false;
    }return true;
  }
}
