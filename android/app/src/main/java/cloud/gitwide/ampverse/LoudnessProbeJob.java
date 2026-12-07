package cloud.gitwide.ampverse;

import android.content.Context;
import android.os.Handler;
import android.os.Looper;
import androidx.media3.common.*;
import androidx.media3.exoplayer.*;
import androidx.media3.exoplayer.audio.AudioSink;
import java.util.ArrayList;
import java.util.OptionalDouble;

/** One serial, silent codec job, owned by the supplied handler. No playback substitutions.
 * The caller owns queue/concurrency and must cancel when its source is released.
 */
@androidx.annotation.OptIn(markerClass=androidx.media3.common.util.UnstableApi.class)
final class LoudnessProbeJob {
  interface Completion {void finished(Double lufs,String error);}
  private final Context context;
  private final Handler handler;
  private final MediaItem item;
  private final Completion completion;
  private final double cueIn;
  private final Double cueOut;
  private ExoPlayer player;
  private ArrayList<long[]> ranges;
  private int excerpt;
  private Double loudest;
  private boolean closed;
  private LoudnessProbeSink currentSink;
  // Duration lookup and each of three finite excerpts have their own bounded
  // decoder budget. Do not spend all four stages' budget on a single stalled read.
  private final Runnable deadline=()->finish(null,"Song loudness excerpt exceeded eight seconds"
      +" (excerpt="+excerpt+", state="+(player==null?-1:player.getPlaybackState())
      +", position_ms="+(player==null?-1:player.getCurrentPosition())
      +", play="+(player!=null&&player.getPlayWhenReady())
      +", suppression="+(player==null?-1:player.getPlaybackSuppressionReason())
      +", range="+(ranges==null||excerpt>=ranges.size()?"unknown":java.util.Arrays.toString(ranges.get(excerpt)))
      +", measured_frames="+(currentSink==null?0:currentSink.measuredFrames())+")");

  LoudnessProbeJob(Context context,Handler handler,MediaItem item,double cueIn,Double cueOut,Completion completion){
    if(completion==null||!Double.isFinite(cueIn)||cueIn<0||cueOut!=null&&(!Double.isFinite(cueOut)||cueOut<=cueIn))
      throw new IllegalArgumentException("Invalid loudness cue region");
    this.context=context.getApplicationContext();this.handler=handler;this.item=item;
    this.cueIn=cueIn;this.cueOut=cueOut;this.completion=completion;
  }
  void start(){
    thread();if(closed||player!=null)throw new IllegalStateException("Loudness job already started");
    handler.postDelayed(deadline,8000);
    try{
      player=build(new LoudnessProbeSink(19200,value->{}));
      player.addListener(new Player.Listener(){
        @Override public void onTimelineChanged(Timeline timeline,int reason){
          if(closed||ranges!=null||timeline.isEmpty())return;
          Timeline.Window window=timeline.getWindow(0,new Timeline.Window());
          if(window.isPlaceholder)return;
          if(window.isLive()||window.isDynamic){finish(null,"Live audio has no finite loudness excerpt");return;}
          // Progressive extractors can publish a real window before discovering duration.
          // Await its next timeline event; the existing job deadline still bounds the wait.
          if(window.getDurationMs()==C.TIME_UNSET)return;
          try{ranges=plan(window.getDurationMs(),cueIn,cueOut);handler.post(()->next());}
          catch(IllegalArgumentException invalid){finish(null,invalid.getMessage());}
        }
        @Override public void onPlayerError(PlaybackException error){if(ranges==null)finish(null,"Song loudness duration could not be read: "+error.getErrorCodeName());}
      });
      player.setMediaItem(item.buildUpon().setClippingConfiguration(MediaItem.ClippingConfiguration.UNSET).build());player.prepare();
    }catch(RuntimeException invalid){finish(null,"Song loudness preparation failed: "+invalid.getClass().getSimpleName());}
  }
  static ArrayList<long[]> plan(long durationMs,double cueIn,Double cueOut){
    if(durationMs<=0||durationMs>21600000||!Double.isFinite(cueIn)||cueIn<0
        ||cueOut!=null&&(!Double.isFinite(cueOut)||cueOut<=cueIn))
      throw new IllegalArgumentException("Song duration or cue region is unavailable");
    double start=cueIn*1000,end=Math.min(durationMs,cueOut==null?durationMs:cueOut*1000);
    if(end<=start)throw new IllegalArgumentException("Song has no playable loudness region");
    ArrayList<long[]> ranges=new ArrayList<>();
    if(end-start<3000)return ranges; // Same explicit short-clip policy as native probe.
    double length=Math.min((end-start)/3,10000);
    for(double fraction:new double[]{.2,.5,.8}){
      long at=Math.round(Math.max(start,Math.min(end-length,start+(end-start)*fraction-length/2)));
      ranges.add(new long[]{at,Math.min(durationMs,Math.round(at+length))});
    }
    return ranges;
  }
  private ExoPlayer build(LoudnessProbeSink sink){
    currentSink=sink;
    DefaultRenderersFactory renderers=new DefaultRenderersFactory(context){
      @Override protected AudioSink buildAudioSink(Context context,boolean floating,boolean parameters){return sink;}
      @Override protected void buildVideoRenderers(Context context,int extensionMode,androidx.media3.exoplayer.mediacodec.MediaCodecSelector selector,boolean fallback,Handler events,androidx.media3.exoplayer.video.VideoRendererEventListener listener,long joining,ArrayList<Renderer> renderers){}
    };
    return new ExoPlayer.Builder(context,renderers).setLooper(handler.getLooper())
        .setLoadControl(new DefaultLoadControl.Builder().setBufferDurationsMs(500,1000,0,0)
            .setTargetBufferBytes(2*1024*1024).setPrioritizeTimeOverSizeThresholds(false).build())
        .setMediaSourceFactory(new StationMediaSourceFactory(context)).build();
  }
  private void next(){
    thread();if(closed)return;
    handler.removeCallbacks(deadline);
    handler.postDelayed(deadline,8000);
    releasePlayer();
    if(excerpt==ranges.size()){
      if(ranges.isEmpty())finish(null,null);
      else if(loudest==null)finish(null,"Song loudness excerpts contain no measurable audio");
      else finish(loudest,null);
      return;
    }
    final int expected=excerpt;
    long[] range=ranges.get(excerpt);
    try{
      LoudnessProbeSink sink=new LoudnessProbeSink(48000*10,value->handler.post(()->measured(expected,value)));
      player=build(sink);
      player.addListener(new Player.Listener(){
        @Override public void onPlayerError(PlaybackException error){if(!closed&&excerpt==expected)finish(null,"Song loudness excerpt failed: "+error.getErrorCodeName());}
      });
      MediaItem clipped=item.buildUpon().setClippingConfiguration(new MediaItem.ClippingConfiguration.Builder()
          .setStartPositionMs(range[0]).setEndPositionMs(range[1]).build()).build();
      player.setMediaItem(clipped);player.prepare();player.play();
    }catch(RuntimeException invalid){finish(null,"Song loudness decoder unavailable: "+invalid.getClass().getSimpleName());}
  }
  private void measured(int expected,OptionalDouble value){
    thread();if(closed||expected!=excerpt)return;
    if(value.isPresent())loudest=loudest==null?value.getAsDouble():Math.max(loudest,value.getAsDouble());
    excerpt++;next();
  }
  void cancel(){thread();if(!closed){closed=true;handler.removeCallbacks(deadline);releasePlayer();}}
  private void finish(Double value,String error){
    thread();if(closed)return;closed=true;handler.removeCallbacks(deadline);releasePlayer();completion.finished(value,error);
  }
  private void releasePlayer(){if(player!=null){ExoPlayer previous=player;player=null;previous.release();}}
  private void thread(){if(Looper.myLooper()!=handler.getLooper())throw new IllegalStateException("Loudness job used from wrong thread");}
}
