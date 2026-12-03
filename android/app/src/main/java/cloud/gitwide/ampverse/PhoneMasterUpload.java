package cloud.gitwide.ampverse;

import java.io.IOException;
import java.util.Arrays;
import java.util.concurrent.ArrayBlockingQueue;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicInteger;
import java.util.concurrent.atomic.AtomicReference;
import java.util.function.BooleanSupplier;

/** Ordered network worker. HTTP acknowledgments never block PCM encoding. */
final class PhoneMasterUpload implements AutoCloseable {
  // At192kbps this is about1.37seconds queued, plus one8KiB in-flight packet.
  // The session also owns its retry copy; HTTP/codec working buffers are separate.
  // A sustained slow receiver fails explicitly; encoded packets are never dropped.
  static final int MAX_QUEUED_BYTES=32768;
  private final ArrayBlockingQueue<byte[]> packets=new ArrayBlockingQueue<>(64);
  private final AtomicInteger queuedBytes=new AtomicInteger();
  private final AtomicReference<IOException> failure=new AtomicReference<>();
  private final PhoneLiveSession session;
  private final MasterPcmQueue pcm;
  private final AtomicBoolean encodingCancelled;
  private final BooleanSupplier selected,eligible;
  private final Runnable cancelEncoder,delivered;
  private final boolean initial;
  private final Thread worker;
  private volatile boolean ready,closing;
  private boolean proofQueued;

  PhoneMasterUpload(PhoneLiveSession session,MasterPcmQueue pcm,AtomicBoolean encodingCancelled,
      BooleanSupplier selected,BooleanSupplier eligible,Runnable cancelEncoder,Runnable delivered){
    this.session=session;this.pcm=pcm;this.encodingCancelled=encodingCancelled;
    this.selected=selected;this.eligible=eligible;this.cancelEncoder=cancelEncoder;this.delivered=delivered;
    initial=session.state()==PhoneLiveSession.State.IDLE;ready=!initial;
    worker=new Thread(this::run,"amp-phone-upload");worker.setDaemon(true);worker.start();
  }

  /** Only the encoder producer calls this; it never waits for network I/O. */
  void packet(byte[] encoded,int length)throws IOException{
    IOException problem=failure.get();if(problem!=null)throw problem;
    if(closing||encodingCancelled.get())throw new PhoneLiveSession.Rejected("Phone broadcast cancelled");
    if(encoded==null||length<1||length>PhoneLiveSession.MAX_PACKET||length>encoded.length)
      throw new IllegalArgumentException("Invalid encoded packet");
    if(!eligible.getAsBoolean())throw new PhoneLiveSession.Rejected("Phone switched to receiving a station");
    if(initial&&!ready){
      if(!proofQueued){
        if(!selected.getAsBoolean())throw new PhoneLiveSession.Rejected("Playback source changed during preparation");
        proofQueued=true;pcm.suspendCapture();
      }
      // Retain every encoded byte, including partial-frame pipe reads. The PCM
      // gate bounds startup output; deleting encoded chunks would splice MP3 frames.
    }
    int bytes=queuedBytes.addAndGet(length);
    if(bytes>MAX_QUEUED_BYTES){queuedBytes.addAndGet(-length);throw new IOException("Phone live upload backlog exceeded its bounded budget");}
    if(!packets.offer(Arrays.copyOf(encoded,length))){
      queuedBytes.addAndGet(-length);throw new IOException("Phone live upload packet budget exceeded");
    }
  }

  IOException failure(){return failure.get();}

  private void run(){
    try{
      while(!closing&&!encodingCancelled.get()){
        byte[] packet=packets.take();queuedBytes.addAndGet(-packet.length);
        if(closing||encodingCancelled.get())break;
        if(!eligible.getAsBoolean())throw new PhoneLiveSession.Rejected("Phone switched to receiving a station");
        if(initial&&!ready){
          if(!selected.getAsBoolean())throw new PhoneLiveSession.Rejected("Playback source changed during preparation");
          session.begin();
          if(closing||encodingCancelled.get())break;
          ready=true;pcm.resumeCapture();
        }
        session.send(packet,packet.length);
        if(!closing&&!encodingCancelled.get())delivered.run();
      }
    }catch(InterruptedException interrupted){
      Thread.currentThread().interrupt();
      if(!closing)failed(new IOException("Phone upload interrupted",interrupted));
    }catch(IOException error){if(!closing)failed(error);}
    catch(RuntimeException error){
      PhoneLiveSession.Rejected invalid=new PhoneLiveSession.Rejected("Phone upload failed");
      invalid.initCause(error);if(!closing)failed(invalid);
    }
  }

  private void failed(IOException error){
    failure.compareAndSet(null,error);encodingCancelled.set(true);cancelEncoder.run();
  }

  @Override public void close()throws IOException{
    closing=true;worker.interrupt();
    boolean interrupted=false,aborted=false;
    try{worker.join(5000);}
    catch(InterruptedException stop){interrupted=true;}
    if(worker.isAlive()){
      // A send may be in its same-sequence retry. Abort that request, then join
      // before this owner can be cleaned up or any replacement attempt can run.
      aborted=true;session.cancel();worker.interrupt();
      try{worker.join(5000);}
      catch(InterruptedException stop){interrupted=true;}
    }
    if(interrupted)Thread.currentThread().interrupt();
    if(worker.isAlive())throw new PhoneLiveSession.Rejected("Phone upload did not stop; reconnect explicitly");
    packets.clear();queuedBytes.set(0);
    if(aborted||interrupted)throw new PhoneLiveSession.Rejected("Phone upload shutdown cancelled; reconnect explicitly");
  }
}
