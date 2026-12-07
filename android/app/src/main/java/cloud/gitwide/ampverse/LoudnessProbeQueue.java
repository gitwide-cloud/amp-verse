package cloud.gitwide.ampverse;

import android.content.Context;
import android.os.*;
import androidx.media3.common.MediaItem;
import java.util.ArrayDeque;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.Semaphore;

/** Service-owned serial decoder queue. Cancellation never publishes a replacement result. */
final class LoudnessProbeQueue implements AutoCloseable {
  final class Request {
    final AtomicBoolean cancelled=new AtomicBoolean();
    final AtomicBoolean returned=new AtomicBoolean();
    final MediaItem item;final double start;final Double end;final Handler delivery;final LoudnessProbeJob.Completion completion;
    Request(MediaItem item,double start,Double end,Handler delivery,LoudnessProbeJob.Completion completion){this.item=item;this.start=start;this.end=end;this.delivery=delivery;this.completion=completion;}
    void cancel(){if(cancelled.compareAndSet(false,true))worker.post(()->cancelRequest(this));}
    void deliver(Double lufs,String error){delivery.post(()->{if(!closed.get()&&!cancelled.get())completion.finished(lufs,error);});}
    void releaseSlot(){if(returned.compareAndSet(false,true))slots.release();}
  }
  private final Context context;
  private final HandlerThread thread=new HandlerThread("AMP-loudness");
  private final Handler worker;
  private final AtomicBoolean closed=new AtomicBoolean();
  private final Semaphore slots=new Semaphore(7);
  private final ArrayDeque<Request> pending=new ArrayDeque<>();
  private Request active;
  private LoudnessProbeJob job;
  LoudnessProbeQueue(Context context){this.context=context.getApplicationContext();thread.start();worker=new Handler(thread.getLooper());}
  Request submit(MediaItem item,double start,Double end,Handler delivery,LoudnessProbeJob.Completion completion){
    if(closed.get())throw new IllegalStateException("Loudness queue closed");
    if(!slots.tryAcquire())throw new IllegalStateException("Too many songs waiting for loudness preparation");
    Request request=new Request(item,start,end,delivery,completion);
    if(!worker.post(()->{
      if(closed.get()||request.cancelled.get()){request.releaseSlot();return;}
      pending.add(request);advance();
    })){request.releaseSlot();throw new IllegalStateException("Loudness queue closed");}return request;
  }
  private void advance(){
    if(closed.get()||active!=null)return;
    while(!pending.isEmpty()){
      Request next=pending.remove();if(next.cancelled.get()){next.releaseSlot();continue;}active=next;
      try{
        job=new LoudnessProbeJob(context,worker,next.item,next.start,next.end,(lufs,error)->{
          if(active!=next)return;active=null;job=null;next.releaseSlot();next.deliver(lufs,error);advance();
        });job.start();
      }catch(RuntimeException invalid){active=null;job=null;next.releaseSlot();next.deliver(null,"Song loudness job could not start");advance();}
      return;
    }
  }
  private void cancelRequest(Request request){
    pending.remove(request);
    if(active==request){if(job!=null)job.cancel();job=null;active=null;advance();}
    request.releaseSlot();
  }
  @Override public void close(){
    if(closed.compareAndSet(false,true))worker.post(()->{
      if(job!=null)job.cancel();job=null;if(active!=null)active.releaseSlot();active=null;
      for(Request request:pending)request.releaseSlot();pending.clear();thread.quitSafely();
    });
  }
}
