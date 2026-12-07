package cloud.gitwide.ampverse;

import android.content.Context;
import android.os.Bundle;
import androidx.media3.common.MediaItem;
import org.json.*;

/** The local phone library has one target; server-owned sources carry their library's target. */
final class PlaybackLoudness {
  static final String KEY="playback-target-lufs",EXTRA="amp-playback-target-lufs";
  static final double DEFAULT=LoudnessTarget.DEFAULT;
  static double validate(double target) {return LoudnessTarget.validate(target);}
  static double local(Context context) {
    return validate(context.getSharedPreferences("settings",0).getFloat(KEY,(float)DEFAULT));
  }
  static double config(JSONObject config)throws JSONException {return LoudnessTarget.config(config);}
  static MediaItem withTarget(MediaItem item,double target) {
    validate(target);Bundle extras=item.mediaMetadata.extras==null?new Bundle():new Bundle(item.mediaMetadata.extras);
    extras.putDouble(EXTRA,target);
    return item.buildUpon().setMediaMetadata(item.mediaMetadata.buildUpon().setExtras(extras).build()).build();
  }
  static double forItem(Context context,MediaItem item) {
    Bundle extras=item.mediaMetadata.extras;Double source=null;
    if(extras!=null&&extras.containsKey(EXTRA)){
      Object value=extras.get(EXTRA);
      if(!(value instanceof Number))throw new IllegalArgumentException("Invalid saved playback target");
      source=((Number)value).doubleValue();
    }
    return LoudnessTarget.resolve(source,()->local(context));
  }
  static double target(MediaItem item,double local) {
    Bundle extras=item.mediaMetadata.extras;
    if(extras!=null&&extras.containsKey(EXTRA)){
      Object value=extras.get(EXTRA);
      if(!(value instanceof Number))throw new IllegalArgumentException("Invalid saved playback target");
      return validate(((Number)value).doubleValue());
    }
    return validate(local);
  }
}
