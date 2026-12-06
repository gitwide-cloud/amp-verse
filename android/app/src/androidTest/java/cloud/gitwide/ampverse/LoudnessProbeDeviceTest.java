package cloud.gitwide.ampverse;

import static org.junit.Assert.*;
import android.content.Context;
import android.os.*;
import androidx.media3.common.MediaItem;
import androidx.test.ext.junit.runners.AndroidJUnit4;
import androidx.test.platform.app.InstrumentationRegistry;
import java.io.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.*;
import org.junit.Test;
import org.junit.runner.RunWith;

/** Actual extractor/codec, generated cache audio only; no household music/output. */
@RunWith(AndroidJUnit4.class)
public final class LoudnessProbeDeviceTest {
  @Test public void malformedSavedLoudnessFailsWithoutSubstitution()throws Exception{
    Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();LoudnessProbeQueue queue=new LoudnessProbeQueue(context);
    HandlerThread thread=new HandlerThread("LoudnessInvalidFixture");thread.start();Handler handler=new Handler(thread.getLooper());
    CountDownLatch finished=new CountDownLatch(1);AtomicReference<Throwable> failure=new AtomicReference<>();
    try{
      handler.post(()->{
        androidx.media3.exoplayer.source.MediaSource source=null;
        androidx.media3.exoplayer.source.MediaSource.MediaSourceCaller caller=(selected,timeline)->failure.set(new AssertionError("Invalid preparation exposed a playback timeline"));
        try{
          Bundle extras=new Bundle();extras.putString("amp-preparation","{\"loudness\":{}}");
          MediaItem item=MediaItem.fromUri("file:///missing-fixture.wav").buildUpon()
              .setMediaMetadata(new androidx.media3.common.MediaMetadata.Builder().setExtras(extras).build()).build();
          source=new StationMediaSourceFactory(context,queue).createMediaSource(item);
          source.prepareSource(caller,null,androidx.media3.exoplayer.analytics.PlayerId.UNSET);
          assertThrows(IOException.class,source::maybeThrowSourceInfoRefreshError);
        }catch(Throwable invalid){failure.set(invalid);}
        finally{if(source!=null)source.releaseSource(caller);finished.countDown();}
      });
      assertTrue(finished.await(3,TimeUnit.SECONDS));assertNull(failure.get());
    }finally{queue.close();thread.quitSafely();thread.join(3000);}
  }
  @Test public void reusedLocalTargetIsNotServerAuthority(){
    Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();LoudnessProbeQueue queue=new LoudnessProbeQueue(context);
    try{
      MediaItem server=PlaybackLoudness.withTarget(MediaItem.fromUri("file:///fixture.wav"),-18);
      Bundle extras=new Bundle(server.mediaMetadata.extras);extras.putBoolean(StreamLoudness.LOCAL_TARGET_EXTRA,true);extras.putDouble(StreamLoudness.PROBE_EXTRA,-20);
      MediaItem local=server.buildUpon().setMediaMetadata(server.mediaMetadata.buildUpon().setExtras(extras).build()).build();
      MediaItem reset=new LoudnessMediaSource(context,queue,local).getMediaItem();
      assertEquals(-22,PlaybackLoudness.target(reset,-22),0);assertFalse(reset.mediaMetadata.extras.containsKey(StreamLoudness.PROBE_EXTRA));
      assertEquals(-18,PlaybackLoudness.target(new LoudnessMediaSource(context,queue,server).getMediaItem(),-22),0);
    }finally{queue.close();}
  }
  private static void little(DataOutputStream out,int value,int bytes)throws IOException{for(int i=0;i<bytes;i++)out.writeByte(value>>>(i*8));}
  private static File mp3(Context context)throws IOException{
    File file=File.createTempFile("loudness-codec-",".mp3",context.getCacheDir());
    try(InputStream input=InstrumentationRegistry.getInstrumentation().getContext().getAssets().open("loudness-probe-tone.mp3");OutputStream out=new FileOutputStream(file)){
      byte[] buffer=new byte[4096];int count,total=0;
      while((count=input.read(buffer))!=-1){total+=count;if(total>65536)throw new IOException("Probe fixture exceeds its bound");out.write(buffer,0,count);}
    }return file;
  }
  private static File wave(Context context)throws IOException{
    return wave(context,.25);
  }
  private static File wave(Context context,double level)throws IOException{
    File file=File.createTempFile("loudness-probe-",".wav",context.getCacheDir());
    try(DataOutputStream out=new DataOutputStream(new BufferedOutputStream(new FileOutputStream(file)))){
      int frames=44100*12,bytes=frames*2;out.writeBytes("RIFF");little(out,36+bytes,4);out.writeBytes("WAVEfmt ");
      little(out,16,4);little(out,1,2);little(out,1,2);little(out,44100,4);little(out,88200,4);little(out,2,2);little(out,16,2);
      out.writeBytes("data");little(out,bytes,4);
      for(int i=0;i<frames;i++)little(out,(short)(32768*level*Math.sin(2*Math.PI*1000*i/44100)),2);
    }return file;
  }
  @Test public void silentExcerptsReachEosWithoutBufferingDeadlock()throws Exception{
    Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();File file=wave(context,0);
    HandlerThread thread=new HandlerThread("LoudnessSilentFixture");thread.start();Handler handler=new Handler(thread.getLooper());
    CountDownLatch finished=new CountDownLatch(1);AtomicReference<Double> result=new AtomicReference<>();AtomicReference<String> failure=new AtomicReference<>();AtomicReference<LoudnessProbeJob> job=new AtomicReference<>();
    try{
      handler.post(()->{LoudnessProbeJob next=new LoudnessProbeJob(context,handler,MediaItem.fromUri(android.net.Uri.fromFile(file)),0,null,(lufs,error)->{result.set(lufs);failure.set(error);finished.countDown();});job.set(next);next.start();});
      assertTrue("Silent excerpt callback deadline",finished.await(12,TimeUnit.SECONDS));assertNull(result.get());
      assertEquals("Song loudness excerpts contain no measurable audio",failure.get());
    }finally{
      CountDownLatch closed=new CountDownLatch(1);handler.post(()->{if(job.get()!=null)job.get().cancel();closed.countDown();});closed.await(3,TimeUnit.SECONDS);thread.quitSafely();thread.join(3000);file.delete();
    }
  }
  @Test public void actualMp3CodecCompletesSilentProbe()throws Exception{
    Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();File file=mp3(context);
    HandlerThread thread=new HandlerThread("LoudnessProbeFixture");thread.start();Handler handler=new Handler(thread.getLooper());
    CountDownLatch finished=new CountDownLatch(1);AtomicReference<Double> result=new AtomicReference<>();AtomicReference<String> failure=new AtomicReference<>();AtomicReference<LoudnessProbeJob> job=new AtomicReference<>();
    try{
      handler.post(()->{LoudnessProbeJob next=new LoudnessProbeJob(context,handler,MediaItem.fromUri(android.net.Uri.fromFile(file)),0,null,(lufs,error)->{result.set(lufs);failure.set(error);finished.countDown();});job.set(next);next.start();});
      assertTrue("Probe callback deadline",finished.await(12,TimeUnit.SECONDS));assertNull(failure.get());assertNotNull(result.get());assertEquals(-15.5,result.get(),.15);
    }finally{
      CountDownLatch closed=new CountDownLatch(1);handler.post(()->{if(job.get()!=null)job.get().cancel();closed.countDown();});closed.await(3,TimeUnit.SECONDS);thread.quitSafely();thread.join(3000);file.delete();
    }
  }
  @Test public void sourceTimelinePublishesOnlyItsMeasuredTarget()throws Exception{
    Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();File file=wave(context);
    HandlerThread thread=new HandlerThread("LoudnessSourceFixture");thread.start();Handler handler=new Handler(thread.getLooper());
    LoudnessProbeQueue queue=new LoudnessProbeQueue(context);
    CountDownLatch finished=new CountDownLatch(1);AtomicReference<MediaItem> result=new AtomicReference<>();
    AtomicReference<androidx.media3.exoplayer.source.MediaSource> source=new AtomicReference<>();AtomicReference<Throwable> failure=new AtomicReference<>();
    androidx.media3.exoplayer.source.MediaSource.MediaSourceCaller caller=(selected,timeline)->{
      if(!timeline.isEmpty()){
        MediaItem measured=timeline.getWindow(0,new androidx.media3.common.Timeline.Window()).mediaItem;
        if(measured.mediaMetadata.extras!=null&&measured.mediaMetadata.extras.containsKey(StreamLoudness.PROBE_EXTRA)){
          result.set(measured);finished.countDown();
        }
      }
    };
    try{
      handler.post(()->{
        try{
          MediaItem item=PlaybackLoudness.withTarget(MediaItem.fromUri(android.net.Uri.fromFile(file)),-18);
          androidx.media3.exoplayer.source.MediaSource next=new StationMediaSourceFactory(context,queue).createMediaSource(item);source.set(next);
          next.prepareSource(caller,null,androidx.media3.exoplayer.analytics.PlayerId.UNSET);
        }catch(Throwable invalid){failure.set(invalid);finished.countDown();}
      });
      boolean ready=finished.await(12,TimeUnit.SECONDS);
      if(!ready){
        CountDownLatch inspected=new CountDownLatch(1);
        handler.post(()->{try{if(source.get()!=null)source.get().maybeThrowSourceInfoRefreshError();}catch(Throwable error){failure.set(error);}finally{inspected.countDown();}});
        assertTrue("Source error inspection deadline",inspected.await(3,TimeUnit.SECONDS));
      }
      assertTrue("Measured source timeline deadline: "+failure.get(),ready);assertNull(failure.get());
      assertNotNull(result.get());assertEquals(-18,PlaybackLoudness.target(result.get(),-14),0);
      StreamLoudness gain=StreamLoudness.from(result.get(),-14);assertNotNull(gain.gainDb);assertEquals(-2.95,gain.gainDb,.15);
    }finally{
      CountDownLatch closed=new CountDownLatch(1);handler.post(()->{if(source.get()!=null)source.get().releaseSource(caller);closed.countDown();});closed.await(3,TimeUnit.SECONDS);
      queue.close();thread.quitSafely();thread.join(3000);file.delete();
    }
  }
}
