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
  private static void little(DataOutputStream out,int value,int bytes)throws IOException{for(int i=0;i<bytes;i++)out.writeByte(value>>>(i*8));}
  private static File wave(Context context)throws IOException{
    File file=File.createTempFile("loudness-probe-",".wav",context.getCacheDir());
    try(DataOutputStream out=new DataOutputStream(new BufferedOutputStream(new FileOutputStream(file)))){
      int frames=44100*12,bytes=frames*2;out.writeBytes("RIFF");little(out,36+bytes,4);out.writeBytes("WAVEfmt ");
      little(out,16,4);little(out,1,2);little(out,1,2);little(out,44100,4);little(out,88200,4);little(out,2,2);little(out,16,2);
      out.writeBytes("data");little(out,bytes,4);
      for(int i=0;i<frames;i++)little(out,(short)(8192*Math.sin(2*Math.PI*1000*i/44100)),2);
    }return file;
  }
  @Test public void actualLocalExtractorCompletesSilentProbe()throws Exception{
    Context context=InstrumentationRegistry.getInstrumentation().getTargetContext();File file=wave(context);
    HandlerThread thread=new HandlerThread("LoudnessProbeFixture");thread.start();Handler handler=new Handler(thread.getLooper());
    CountDownLatch finished=new CountDownLatch(1);AtomicReference<Double> result=new AtomicReference<>();AtomicReference<String> failure=new AtomicReference<>();AtomicReference<LoudnessProbeJob> job=new AtomicReference<>();
    try{
      handler.post(()->{LoudnessProbeJob next=new LoudnessProbeJob(context,handler,MediaItem.fromUri(android.net.Uri.fromFile(file)),0,null,(lufs,error)->{result.set(lufs);failure.set(error);finished.countDown();});job.set(next);next.start();});
      assertTrue("Probe callback deadline",finished.await(12,TimeUnit.SECONDS));assertNull(failure.get());assertNotNull(result.get());assertEquals(-15.05,result.get(),.15);
    }finally{
      CountDownLatch closed=new CountDownLatch(1);handler.post(()->{if(job.get()!=null)job.get().cancel();closed.countDown();});closed.await(3,TimeUnit.SECONDS);thread.quitSafely();thread.join(3000);file.delete();
    }
  }
}
