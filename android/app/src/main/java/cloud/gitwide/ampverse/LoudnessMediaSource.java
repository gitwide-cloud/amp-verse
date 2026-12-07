package cloud.gitwide.ampverse;

import android.content.Context;
import android.os.*;
import androidx.media3.common.*;
import androidx.media3.datasource.TransferListener;
import androidx.media3.exoplayer.source.*;
import androidx.media3.exoplayer.upstream.Allocator;
import java.io.IOException;
import org.json.JSONObject;

/** A source cannot expose decoded playback until its own session measurement is ready. */
@androidx.annotation.OptIn(markerClass=androidx.media3.common.util.UnstableApi.class)
final class LoudnessMediaSource extends CompositeMediaSource<Void> {
  private final Context context;
  private final LoudnessProbeQueue queue;
  private final StationMediaSourceFactory factory;
  private volatile MediaItem original;
  private final boolean localTarget;
  private volatile MediaItem prepared;
  private volatile MediaSource child;
  private LoudnessProbeQueue.Request request;
  private IOException failure;
  private boolean released;
  LoudnessMediaSource(Context context,LoudnessProbeQueue queue,MediaItem item){
    this(context,queue,item,new StationMediaSourceFactory(context));
  }
  LoudnessMediaSource(Context context,LoudnessProbeQueue queue,MediaItem item,StationMediaSourceFactory factory){
    this.context=context;this.queue=queue;this.factory=factory;
    Bundle extras=item.mediaMetadata.extras==null?new Bundle():new Bundle(item.mediaMetadata.extras);
    boolean transientMetadata=extras.containsKey(StreamLoudness.PROBE_EXTRA)
        ||extras.containsKey(StreamLoudness.LOCAL_TARGET_EXTRA);
    extras.remove(StreamLoudness.PROBE_EXTRA); // A prior source's transient result is never a new load's authority.
    if(extras.getBoolean(StreamLoudness.LOCAL_TARGET_EXTRA,false))extras.remove(PlaybackLoudness.EXTRA);
    extras.remove(StreamLoudness.LOCAL_TARGET_EXTRA);
    localTarget=!extras.containsKey(PlaybackLoudness.EXTRA);
    original=transientMetadata?item.buildUpon().setMediaMetadata(item.mediaMetadata.buildUpon().setExtras(extras).build()).build():item;prepared=original;
  }
  static boolean eligible(MediaItem item){
    if(item.localConfiguration==null||item.mediaId.equals("amp-radio")||item.mediaId.startsWith("amp-podcast:"))return false;
    android.net.Uri uri=item.localConfiguration.uri;
    if(StationMediaSourceFactory.adaptive(uri))return false;
    String scheme=uri.getScheme(),path=uri.getPath();
    if(PrivateLibraryPlayback.owns(item)||"content".equals(scheme)||"file".equals(scheme))return true;
    return ("https".equals(scheme)||"http".equals(scheme))&&path!=null
        &&path.toLowerCase(java.util.Locale.ROOT).matches(".*\\.(mp3|wav|flac|ogg|m4a|aac)$");
  }
  @Override public MediaItem getMediaItem(){return prepared;}
  @Override public boolean canUpdateMediaItem(MediaItem item){
    MediaSource selected=child;
    return selected!=null&&AdvisoryMediaItem.onlyManualChanged(prepared,item)&&selected.canUpdateMediaItem(item);
  }
  @Override public void updateMediaItem(MediaItem item){
    if(!canUpdateMediaItem(item))throw new IllegalArgumentException("Only a ready source's content marking can update in place");
    try{original=AdvisoryMediaItem.withManual(original,AdvisoryMediaItem.manual(item));}
    catch(org.json.JSONException invalid){throw new IllegalArgumentException("Invalid content marking",invalid);}
    prepared=item;child.updateMediaItem(item);
  }

  @Override protected void prepareSourceInternal(TransferListener listener){
    super.prepareSourceInternal(listener);released=false;failure=null;
    try{
      double target=PlaybackLoudness.forItem(context,original);
      if(StreamLoudness.from(original,target).gainDb!=null){ready(freeze(original,target));return;}
      JSONObject prep=new JSONObject(original.mediaMetadata.extras==null?"{}":original.mediaMetadata.extras.getString("amp-preparation","{}"));
      if(prep.has("mix_loudness")||prep.has("loudness"))throw new IOException("Saved loudness is invalid or stale; refresh preparation before playback");
      double start=prep.has("cue_in")?prep.getDouble("cue_in"):0;
      Double end=prep.has("cue_out")&&!prep.isNull("cue_out")?prep.getDouble("cue_out"):null;
      MediaItem.ClippingConfiguration clip=original.clippingConfiguration;
      start=Math.max(start,clip.startPositionMs/1000.);
      if(clip.endPositionMs!=C.TIME_END_OF_SOURCE)end=end==null?clip.endPositionMs/1000.:Math.min(end,clip.endPositionMs/1000.);
      request=queue.submit(original,start,end,new Handler(Looper.myLooper()),(lufs,error)->{
        if(released)return;
        if(error!=null){failure=new IOException(error);return;}
        Bundle extras=original.mediaMetadata.extras==null?new Bundle():new Bundle(original.mediaMetadata.extras);
        if(lufs!=null)extras.putDouble(StreamLoudness.PROBE_EXTRA,lufs);
        // Freeze target alongside measurement; later preference changes apply only to new sources.
        MediaItem measured=freeze(original.buildUpon().setMediaMetadata(original.mediaMetadata.buildUpon().setExtras(extras).build()).build(),target);
        ready(measured);
      });
    }catch(Exception invalid){failure=new IOException("Song loudness preparation failed",invalid);}
  }
  private MediaItem freeze(MediaItem item,double target){
    MediaItem frozen=PlaybackLoudness.withTarget(item,target);
    if(!localTarget)return frozen;
    Bundle extras=new Bundle(frozen.mediaMetadata.extras);extras.putBoolean(StreamLoudness.LOCAL_TARGET_EXTRA,true);
    return frozen.buildUpon().setMediaMetadata(frozen.mediaMetadata.buildUpon().setExtras(extras).build()).build();
  }
  private void ready(MediaItem item){
    try{prepared=item;child=factory.createUnprobed(item);prepareChildSource(null,child);}
    catch(RuntimeException invalid){failure=new IOException("Prepared song source could not be opened",invalid);}
  }
  @Override protected void onChildSourceInfoRefreshed(Void id,MediaSource source,Timeline timeline){refreshSourceInfo(timeline);}
  @Override public void maybeThrowSourceInfoRefreshError()throws IOException{if(failure!=null)throw failure;super.maybeThrowSourceInfoRefreshError();}
  @Override public MediaPeriod createPeriod(MediaSource.MediaPeriodId id,Allocator allocator,long startUs){
    if(child==null)throw new IllegalStateException("Loudness source is not ready");return child.createPeriod(id,allocator,startUs);
  }
  @Override public void releasePeriod(MediaPeriod period){child.releasePeriod(period);}
  @Override protected void releaseSourceInternal(){
    released=true;if(request!=null)request.cancel();request=null;super.releaseSourceInternal();child=null;prepared=original;
  }
}
